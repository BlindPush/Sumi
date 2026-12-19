use serde_json::{json, Value};
use std::time::Duration;
#[derive(serde::Deserialize)]
pub struct Request {
    pub id: u32,
    pub base: String,
    pub model: String,
    pub prompt: String,
    pub text: String,
    pub stream: bool,
}
pub fn endpoint(base: &str) -> Result<reqwest::Url, String> {
    let mut url = reqwest::Url::parse(base.trim()).map_err(|_| "API 地址格式有误")?;
    let local = matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
    if !(url.scheme() == "https" || (local && url.scheme() == "http"))
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(
            "请填写 HTTPS 地址，只有本机服务可用 HTTP。请移除账号、查询参数和片段。".into(),
        );
    }
    let path = url.path().trim_end_matches('/');
    let path = if path.ends_with("/chat/completions") {
        path.to_string()
    } else {
        format!("{path}/chat/completions")
    };
    url.set_path(&path);
    Ok(url)
}

pub async fn send(
    req: Request,
    key: Option<String>,
    mut on_text: impl FnMut(&str) -> Result<(), String>,
) -> Result<String, String> {
    let mut output = String::new();
    let mut events = |delta: &str| {
        output.push_str(delta);
        on_text(delta)
    };
    let url = endpoint(&req.base)?;

    if url.host_str() == Some("api.deepseek.com") && key.is_none() {
        return Err("请先在设置中填写 DeepSeek API Key".into());
    }
    let mut payload = json!({"model":req.model,"stream":req.stream,"messages":[{"role":"system","content":req.prompt},{"role":"user","content":req.text}]});
    if url.host_str() == Some("api.deepseek.com") {
        payload["thinking"] = json!({"type":"disabled"});
    }
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(120))
        .connect_timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())?;
    let mut call = client.post(url).json(&payload);
    if let Some(k) = key {
        call = call.bearer_auth(k)
    }
    let mut response = call.send().await.map_err(|e| {
        if e.is_timeout() {
            "连接超时，请检查网络或稍后重试"
        } else {
            "连接失败，请检查 API 地址、网络和证书"
        }
    })?;
    if !response.status().is_success() {
        let hint = match response.status().as_u16() {
            401 | 403 => "请检查 API Key 及模型权限",
            402 => "账户余额不足",
            404 => "请检查接口地址与模型名称",
            429 => "请求过于频繁，请稍后重试",
            400 | 422 => "请检查模型名和接口参数",
            _ => "请检查接口配置或稍后重试",
        };
        return Err(format!("HTTP {} · {hint}", response.status().as_u16()));
    }
    let sse = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|s| s.contains("text/event-stream"));
    let mut buf = Vec::new();
    let mut total = 0;
    while let Some(chunk) = response.chunk().await.map_err(|_| "响应中断，请重试")? {
        total += chunk.len();
        if total > 16 * 1024 * 1024 {
            return Err("响应过大".into());
        }
        buf.extend_from_slice(&chunk);
        if sse {
            while let Some(n) = buf.iter().position(|b| *b == b'\n') {
                let line: Vec<_> = buf.drain(..=n).collect();
                if packet(&line, &mut events, true)? {
                    return Ok(output);
                }
            }
        }
    }
    if !buf.is_empty() {
        packet(&buf, &mut events, sse)?;
    }
    Ok(output)
}
fn packet(
    line: &[u8],
    events: &mut impl FnMut(&str) -> Result<(), String>,
    sse: bool,
) -> Result<bool, String> {
    let line = std::str::from_utf8(line)
        .map_err(|_| "响应编码无效")?
        .trim();
    let data = if sse {
        match line.strip_prefix("data:") {
            Some(t) => t.trim(),
            None => return Ok(false),
        }
    } else {
        line
    };
    if data == "[DONE]" {
        return Ok(true);
    }
    if data.is_empty() {
        return Ok(false);
    }
    let v: Value =
        serde_json::from_str(data).map_err(|_| "接口未返回兼容的 JSON，请尝试关闭流式输出")?;
    if v.get("error").is_some() {
        return Err("服务返回错误，请检查模型与配额".into());
    }
    let choice = &v["choices"][0];
    if let Some(t) = choice["delta"]["content"]
        .as_str()
        .or_else(|| choice["message"]["content"].as_str())
    {
        events(t)?;
    }
    if choice["finish_reason"] == "length" {
        return Err("已达到模型输出上限，显示部分结果".into());
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };

    #[test]
    fn normalize() {
        for base in [
            "https://example.org/v1",
            "https://example.org/v1/",
            "https://example.org/v1/chat/completions/",
        ] {
            assert_eq!(
                endpoint(base).unwrap().as_str(),
                "https://example.org/v1/chat/completions"
            )
        }
        for base in [
            "http://example.org",
            "https://alice@example.org/v1",
            "https://example.org/?key=x",
            "ftp://localhost",
            "http://localhost.example.org",
        ] {
            assert!(endpoint(base).is_err())
        }
        assert!(endpoint("http://[::1]:11434/v1").is_ok());
    }
    async fn request(
        status: &'static str,
        mime: &'static str,
        body: &'static str,
    ) -> Result<String, String> {
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/v1", socket.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (mut conn, _) = socket.accept().unwrap();
            conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut buf = vec![];
            let mut chunk = [0u8; 2048];
            loop {
                let n = conn.read(&mut chunk).unwrap();
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
                if buf.ends_with(b"}") {
                    break;
                }
            }
            let text = String::from_utf8(buf).unwrap();
            assert!(text.starts_with("POST /v1/chat/completions "));
            assert!(text
                .to_lowercase()
                .contains("authorization: bearer test-only"));
            let json: Value = serde_json::from_str(text.split_once("\r\n\r\n").unwrap().1).unwrap();
            assert_eq!(json["messages"][1]["content"], "你好");
            assert!(json.get("thinking").is_none());
            write!(conn,"HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len()).unwrap();
            for c in body.as_bytes().chunks(4) {
                conn.write_all(c).unwrap()
            }
        });
        let mut txt = String::new();
        let res = send(
            Request {
                id: 0,
                base,
                model: "test".into(),
                prompt: "demo".into(),
                text: "你好".into(),
                stream: mime.contains("event-stream"),
            },
            Some("test-only".into()),
            |s| {
                txt.push_str(s);
                Ok(())
            },
        )
        .await;
        server.join().unwrap();
        if let Ok(s) = &res {
            assert_eq!(s, &txt)
        }
        res
    }
    #[tokio::test]
    async fn stream() {
        let text=request("200 OK","text/event-stream; charset=utf-8",": keep-alive\r\n\r\ndata: {\"choices\":[{\"delta\":{\"reasoning_content\":\"ignore\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"你\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"好\"}}]}\n\ndata: [DONE]\n\n").await.unwrap();
        assert_eq!(text, "你好")
    }
    #[tokio::test]
    async fn plain_json() {
        let text = request(
            "200 OK",
            "application/json",
            r#"{"choices":[{"message":{"content":"success"}}]}"#,
        )
        .await
        .unwrap();
        assert_eq!(text, "success");
    }
    #[tokio::test]
    async fn error_status() {
        assert!(request("401 Unauthorized", "application/json", "{}")
            .await
            .unwrap_err()
            .contains("401"));
    }
}

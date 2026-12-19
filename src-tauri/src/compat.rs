// UIA often sees a single custom surface in these chat clients.
// A drag is only a candidate until the user explicitly presses a toolbar action.
pub fn chat_client(exe: &str) -> bool {
    matches!(
        exe.rsplit(['\\', '/'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "weixin.exe"
            | "wechat.exe"
            | "wechatappex.exe"
            | "weixinappex.exe"
            | "wxwork.exe"
            | "qq.exe"
            | "tim.exe"
            | "dingtalk.exe"
            | "feishu.exe"
            | "lark.exe"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wechat_names() {
        for name in [
            r"C:\Program Files\Tencent\Weixin\Weixin.exe",
            "WeChat.EXE",
            "WXWork.exe",
            "WeChatAppEx.exe",
            "QQ.exe",
            "Feishu.exe",
        ] {
            assert!(chat_client(name));
        }
        for name in [
            "wechat.exe.bak",
            "notwechat.exe",
            "powershell.exe",
            "cmd.exe",
            "",
        ] {
            assert!(!chat_client(name));
        }
    }
}

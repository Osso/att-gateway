use anyhow::{Context, Result};
use scraper::{Html, Selector};

use crate::client::{GatewayClient, extract_nonce};

pub fn broadband(client: &GatewayClient) -> Result<()> {
    let html = client.get_page("/cgi-bin/home.ha")?;
    let nonce = extract_nonce_for_form(&html, "crestart.ha")
        .context("No nonce found for broadband restart form")?;

    let fields = [("nonce", nonce.as_str()), ("Broadband", "Restart")];
    client.post_form("/cgi-bin/crestart.ha?1", &fields)?;
    eprintln!("Broadband restart initiated.");
    Ok(())
}

fn extract_nonce_for_form(html: &str, action_contains: &str) -> Option<String> {
    let doc = Html::parse_document(html);
    let form_sel = Selector::parse("form").ok()?;
    let nonce_sel = Selector::parse("input[name='nonce']").ok()?;
    for form in doc.select(&form_sel) {
        let action = form.value().attr("action").unwrap_or("");
        if action.contains(action_contains) {
            if let Some(input) = form.select(&nonce_sel).next() {
                return input.value().attr("value").map(str::to_string);
            }
        }
    }
    None
}

pub fn device(client: &GatewayClient) -> Result<()> {
    eprintln!("WARNING: This will fully reboot the gateway. It takes ~145 seconds.");

    let html = client.get_page("/cgi-bin/restart.ha")?;
    let nonce = extract_nonce(&html).context("No nonce found on restart page")?;

    let fields = [("nonce", nonce.as_str()), ("Restart", "Restart")];
    // Connection reset is expected — gateway drops the connection as it reboots
    match client.post_form("/cgi-bin/restart.ha", &fields) {
        Ok(_) | Err(_) => {}
    }
    eprintln!("Device reboot initiated.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::MockGateway;

    #[test]
    fn extracts_nonce_from_matching_form_action() {
        let html = r#"
            <form action="/cgi-bin/other.ha">
                <input name="nonce" value="wrong">
            </form>
            <form action="/cgi-bin/crestart.ha?1">
                <input name="nonce" value="right">
            </form>
        "#;

        assert_eq!(
            extract_nonce_for_form(html, "crestart.ha"),
            Some("right".to_string())
        );
        assert_eq!(extract_nonce_for_form(html, "missing.ha"), None);
    }

    #[test]
    fn invalid_form_selector_or_missing_nonce_returns_none() {
        assert_eq!(
            extract_nonce_for_form(
                r#"<form action="/cgi-bin/crestart.ha"></form>"#,
                "crestart.ha"
            ),
            None
        );
    }

    #[test]
    fn broadband_restart_posts_nonce_to_restart_endpoint() {
        fn handler(line: &str) -> (&'static str, String) {
            if line.starts_with("GET /cgi-bin/home.ha") {
                (
                    "200 OK",
                    r#"<form action="/cgi-bin/crestart.ha?1"><input name="nonce" value="broad"></form>"#
                        .to_string(),
                )
            } else {
                ("200 OK", "posted".to_string())
            }
        }
        let server = MockGateway::start(handler);
        let client = GatewayClient::new(server.host()).unwrap();

        broadband(&client).unwrap();

        assert!(server.requests().iter().any(|request| {
            request.starts_with("POST /cgi-bin/crestart.ha?1") && request.contains("nonce=broad")
        }));
    }

    #[test]
    fn device_restart_treats_post_failure_as_expected_reboot_disconnect() {
        fn handler(line: &str) -> (&'static str, String) {
            if line.starts_with("GET /cgi-bin/restart.ha") {
                ("200 OK", r#"<input name="nonce" value="dev">"#.to_string())
            } else {
                ("500 Internal Server Error", "rebooting".to_string())
            }
        }
        let server = MockGateway::start(handler);
        let client = GatewayClient::new(server.host()).unwrap();

        device(&client).unwrap();

        assert!(server.requests().iter().any(|request| {
            request.starts_with("POST /cgi-bin/restart.ha") && request.contains("nonce=dev")
        }));
    }
}

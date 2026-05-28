use anyhow::{Context, Result};
use scraper::{Html, Selector};

use crate::client::{GatewayClient, extract_nonce};

pub fn broadband(client: &GatewayClient) -> Result<()> {
    let html = client.get_page("/cgi-bin/home.ha")?;
    let nonce = extract_nonce_for_form(&html, "crestart.ha")
        .context("No nonce found for broadband restart form")?;

    let fields = [
        ("nonce", nonce.as_str()),
        ("Broadband", "Restart"),
    ];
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

    let fields = [
        ("nonce", nonce.as_str()),
        ("Restart", "Restart"),
    ];
    // Connection reset is expected — gateway drops the connection as it reboots
    match client.post_form("/cgi-bin/restart.ha", &fields) {
        Ok(_) | Err(_) => {}
    }
    eprintln!("Device reboot initiated.");
    Ok(())
}

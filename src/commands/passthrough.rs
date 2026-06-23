use anyhow::{Context, Result};
use scraper::Html;
use serde_json::json;
use std::thread;
use std::time::Duration;

use crate::client::{GatewayClient, extract_nonce, select_attr, selected_option_value};

pub fn show(client: &GatewayClient) -> Result<()> {
    let html = client.get_page("/cgi-bin/ippass.ha")?;
    let config = parse_passthrough_page(&html)?;
    println!("{}", serde_json::to_string_pretty(&config)?);
    Ok(())
}

pub fn set(
    client: &GatewayClient,
    mode: &str,
    passthrough_mode: Option<&str>,
    mac: Option<&str>,
) -> Result<()> {
    // Get current config to fill in defaults
    let html = client.get_page("/cgi-bin/ippass.ha")?;
    let nonce = extract_nonce(&html).context("No nonce on ippass.ha")?;
    let current = parse_passthrough_page(&html)?;

    let allocmode = map_alloc_mode(mode);
    let passmode = passthrough_mode.unwrap_or_else(|| {
        current["passthrough_mode"]
            .as_str()
            .unwrap_or("dhcps-fixed")
    });
    let mac_addr = mac.unwrap_or_else(|| current["mac_address"].as_str().unwrap_or(""));

    post_passthrough(client, &nonce, allocmode, passmode, mac_addr)?;
    eprintln!("Passthrough updated.");
    Ok(())
}

pub fn toggle(client: &GatewayClient, mac: Option<&str>) -> Result<()> {
    // Get current config
    let html = client.get_page("/cgi-bin/ippass.ha")?;
    let current = parse_passthrough_page(&html)?;

    let current_mac = mac
        .or_else(|| current["mac_address"].as_str())
        .unwrap_or("")
        .to_string();
    let current_passmode = current["passthrough_mode"]
        .as_str()
        .unwrap_or("dhcps-fixed")
        .to_string();

    // Turn off
    eprintln!("Turning passthrough off...");
    let nonce = extract_nonce(&html).context("No nonce for off step")?;
    post_passthrough(client, &nonce, "normal", &current_passmode, &current_mac)?;

    eprintln!("Waiting 5 seconds...");
    thread::sleep(Duration::from_secs(5));

    // Turn back on — fetch fresh page for new nonce
    let html2 = client.get_page("/cgi-bin/ippass.ha")?;
    let nonce2 = extract_nonce(&html2).context("No nonce for on step")?;
    eprintln!("Turning passthrough on with MAC {current_mac}...");
    post_passthrough(
        client,
        &nonce2,
        "passthrough",
        &current_passmode,
        &current_mac,
    )?;
    eprintln!("Done.");
    Ok(())
}

fn post_passthrough(
    client: &GatewayClient,
    nonce: &str,
    allocmode: &str,
    passmode: &str,
    mac: &str,
) -> Result<()> {
    let fields = [
        ("nonce", nonce),
        ("allocmode", allocmode),
        ("passmode", passmode),
        ("ippassmaclist", mac),
        ("passmac", mac),
        ("defsrvint", ""),
        ("dhcpday", "0"),
        ("dhcphour", "0"),
        ("dhcpmin", "10"),
        ("dhcpsec", "0"),
        ("Save", "Save"),
    ];
    client.post_form("/cgi-bin/ippass.ha", &fields)?;
    Ok(())
}

fn parse_passthrough_page(html: &str) -> Result<serde_json::Value> {
    let doc = Html::parse_document(html);

    let allocation_mode = selected_option_value(&doc, "select[name='allocmode']")
        .unwrap_or_else(|| "normal".to_string());
    let passthrough_mode = selected_option_value(&doc, "select[name='passmode']")
        .unwrap_or_else(|| "dhcps-fixed".to_string());
    let mac_address = select_attr(&doc, "input[name='passmac']", "value").unwrap_or_default();
    let device_list = parse_device_list(&doc);
    let dhcp_lease = parse_dhcp_lease(&doc);

    Ok(json!({
        "allocation_mode": map_alloc_mode_display(&allocation_mode),
        "passthrough_mode": passthrough_mode,
        "mac_address": mac_address,
        "device_list": device_list,
        "dhcp_lease": dhcp_lease
    }))
}

fn parse_device_list(doc: &Html) -> Vec<serde_json::Value> {
    let sel = scraper::Selector::parse("select[name='ippassmaclist'] option").unwrap();
    doc.select(&sel)
        .filter_map(|opt| {
            let val = opt.value().attr("value")?;
            if val.is_empty() {
                return None;
            }
            let text: String = opt.text().collect::<String>();
            let (name, mac) = split_device_option(&text, val);
            Some(json!({"mac": mac, "name": name}))
        })
        .collect()
}

fn split_device_option(text: &str, value: &str) -> (String, String) {
    if let Some(slash) = text.rfind('/') {
        (
            text[..slash].trim().to_string(),
            text[slash + 1..].trim().to_string(),
        )
    } else {
        (String::new(), value.to_string())
    }
}

fn parse_dhcp_lease(doc: &Html) -> serde_json::Value {
    let dhcp_day = input_value(doc, "input[name='dhcpday']").unwrap_or_else(|| "0".to_string());
    let dhcp_hour = input_value(doc, "input[name='dhcphour']").unwrap_or_else(|| "0".to_string());
    let dhcp_min = input_value(doc, "input[name='dhcpmin']").unwrap_or_else(|| "10".to_string());
    let dhcp_sec = input_value(doc, "input[name='dhcpsec']").unwrap_or_else(|| "0".to_string());

    json!({
        "days": dhcp_day.parse::<u32>().unwrap_or(0),
        "hours": dhcp_hour.parse::<u32>().unwrap_or(0),
        "minutes": dhcp_min.parse::<u32>().unwrap_or(10),
        "seconds": dhcp_sec.parse::<u32>().unwrap_or(0),
    })
}

fn input_value(doc: &Html, selector: &str) -> Option<String> {
    let sel = scraper::Selector::parse(selector).ok()?;
    doc.select(&sel)
        .next()?
        .value()
        .attr("value")
        .map(str::to_string)
}

fn map_alloc_mode(mode: &str) -> &str {
    match mode {
        "off" => "normal",
        "default-server" => "defaultserver",
        "passthrough" => "passthrough",
        other => other,
    }
}

fn map_alloc_mode_display(raw: &str) -> &str {
    match raw {
        "normal" => "off",
        "defaultserver" => "default_server",
        "passthrough" => "passthrough",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::MockGateway;

    #[test]
    fn parses_passthrough_page_with_devices_and_lease() {
        let html = r#"
            <html>
                <input name="nonce" value="nonce-1">
                <select name="allocmode">
                    <option value="normal">Off</option>
                    <option value="passthrough" selected>Passthrough</option>
                </select>
                <select name="passmode">
                    <option value="dhcps-dynamic">Dynamic</option>
                    <option value="dhcps-fixed" selected>Fixed</option>
                </select>
                <input name="passmac" value="AA:BB:CC:DD:EE:FF">
                <select name="ippassmaclist">
                    <option value="">Choose</option>
                    <option value="11:22">Console/11:22</option>
                    <option value="33:44">33:44</option>
                </select>
                <input name="dhcpday" value="1">
                <input name="dhcphour" value="2">
                <input name="dhcpmin" value="3">
                <input name="dhcpsec" value="4">
            </html>
        "#;

        let parsed = parse_passthrough_page(html).unwrap();

        assert_eq!(parsed["allocation_mode"], "passthrough");
        assert_eq!(parsed["passthrough_mode"], "dhcps-fixed");
        assert_eq!(parsed["mac_address"], "AA:BB:CC:DD:EE:FF");
        assert_eq!(parsed["device_list"][0]["name"], "Console");
        assert_eq!(parsed["device_list"][0]["mac"], "11:22");
        assert_eq!(parsed["device_list"][1]["name"], "");
        assert_eq!(parsed["device_list"][1]["mac"], "33:44");
        assert_eq!(parsed["dhcp_lease"]["days"], 1);
        assert_eq!(parsed["dhcp_lease"]["minutes"], 3);
    }

    #[test]
    fn passthrough_parser_uses_defaults_for_missing_or_invalid_fields() {
        let parsed = parse_passthrough_page(r#"<input name="dhcpmin" value="bad">"#).unwrap();

        assert_eq!(parsed["allocation_mode"], "off");
        assert_eq!(parsed["passthrough_mode"], "dhcps-fixed");
        assert_eq!(parsed["mac_address"], "");
        assert_eq!(parsed["dhcp_lease"]["days"], 0);
        assert_eq!(parsed["dhcp_lease"]["minutes"], 10);
    }

    #[test]
    fn maps_gateway_allocation_modes() {
        assert_eq!(map_alloc_mode("off"), "normal");
        assert_eq!(map_alloc_mode("default-server"), "defaultserver");
        assert_eq!(map_alloc_mode("passthrough"), "passthrough");
        assert_eq!(map_alloc_mode("custom"), "custom");
        assert_eq!(map_alloc_mode_display("normal"), "off");
        assert_eq!(map_alloc_mode_display("defaultserver"), "default_server");
        assert_eq!(map_alloc_mode_display("passthrough"), "passthrough");
        assert_eq!(map_alloc_mode_display("custom"), "custom");
    }

    #[test]
    fn toggle_command_remains_reachable_without_waiting_in_tests() {
        let command = toggle;
        let _ = command;
    }

    #[test]
    fn show_and_set_use_gateway_page_and_submit_defaults() {
        fn handler(line: &str) -> (&'static str, String) {
            if line.starts_with("GET /cgi-bin/ippass.ha") {
                ("200 OK", passthrough_html())
            } else {
                ("200 OK", "saved".to_string())
            }
        }
        let server = MockGateway::start(handler);
        let client = GatewayClient::new(server.host()).unwrap();

        show(&client).unwrap();
        set(&client, "off", None, None).unwrap();

        let requests = server.requests();
        assert!(
            requests
                .iter()
                .any(|request| request.starts_with("GET /cgi-bin/ippass.ha"))
        );
        assert!(requests.iter().any(|request| {
            request.starts_with("POST /cgi-bin/ippass.ha")
                && request.contains("nonce=nonce-1")
                && request.contains("allocmode=normal")
                && request.contains("passmac=AA%3ABB%3ACC%3ADD%3AEE%3AFF")
        }));
    }

    #[test]
    fn set_uses_explicit_passthrough_options() {
        fn handler(line: &str) -> (&'static str, String) {
            if line.starts_with("GET /cgi-bin/ippass.ha") {
                ("200 OK", passthrough_html())
            } else {
                ("200 OK", "saved".to_string())
            }
        }
        let server = MockGateway::start(handler);
        let client = GatewayClient::new(server.host()).unwrap();

        set(&client, "default-server", Some("manual"), Some("11:22")).unwrap();

        assert!(server.requests().iter().any(|request| {
            request.starts_with("POST /cgi-bin/ippass.ha")
                && request.contains("allocmode=defaultserver")
                && request.contains("passmode=manual")
                && request.contains("passmac=11%3A22")
        }));
    }

    fn passthrough_html() -> String {
        r#"
            <input name="nonce" value="nonce-1">
            <select name="allocmode"><option value="passthrough" selected>Passthrough</option></select>
            <select name="passmode"><option value="dhcps-fixed" selected>Fixed</option></select>
            <input name="passmac" value="AA:BB:CC:DD:EE:FF">
            <input name="dhcpmin" value="10">
        "#
        .to_string()
    }
}

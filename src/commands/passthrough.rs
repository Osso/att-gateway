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
        current["passthrough_mode"].as_str().unwrap_or("dhcps-fixed")
    });
    let mac_addr = mac.unwrap_or_else(|| {
        current["mac_address"].as_str().unwrap_or("")
    });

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
    post_passthrough(client, &nonce2, "passthrough", &current_passmode, &current_mac)?;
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
        .unwrap_or_default();
    let passthrough_mode = selected_option_value(&doc, "select[name='passmode']")
        .unwrap_or_default();
    let mac_address = select_attr(&doc, "input[name='passmac']", "value")
        .unwrap_or_default();

    // Parse device list
    let sel = scraper::Selector::parse("select[name='ippassmaclist'] option").unwrap();
    let device_list: Vec<serde_json::Value> = doc.select(&sel)
        .filter_map(|opt| {
            let val = opt.value().attr("value")?;
            if val.is_empty() {
                return None;
            }
            // value format: "mac>Name/mac" or just "mac"
            // text is "Name/mac" or just "mac"
            let text: String = opt.text().collect::<String>();
            // Try to split name from mac
            let (name, mac) = if let Some(slash) = text.rfind('/') {
                (text[..slash].trim().to_string(), text[slash + 1..].trim().to_string())
            } else {
                (String::new(), val.to_string())
            };
            Some(json!({"mac": mac, "name": name}))
        })
        .collect();

    // Lease time fields
    let dhcp_day = input_value(&doc, "input[name='dhcpday']").unwrap_or_else(|| "0".to_string());
    let dhcp_hour = input_value(&doc, "input[name='dhcphour']").unwrap_or_else(|| "0".to_string());
    let dhcp_min = input_value(&doc, "input[name='dhcpmin']").unwrap_or_else(|| "10".to_string());
    let dhcp_sec = input_value(&doc, "input[name='dhcpsec']").unwrap_or_else(|| "0".to_string());

    Ok(json!({
        "allocation_mode": map_alloc_mode_display(&allocation_mode),
        "passthrough_mode": passthrough_mode,
        "mac_address": mac_address,
        "device_list": device_list,
        "dhcp_lease": {
            "days": dhcp_day.parse::<u32>().unwrap_or(0),
            "hours": dhcp_hour.parse::<u32>().unwrap_or(0),
            "minutes": dhcp_min.parse::<u32>().unwrap_or(10),
            "seconds": dhcp_sec.parse::<u32>().unwrap_or(0),
        }
    }))
}

fn input_value(doc: &Html, selector: &str) -> Option<String> {
    let sel = scraper::Selector::parse(selector).ok()?;
    doc.select(&sel).next()?.value().attr("value").map(str::to_string)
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

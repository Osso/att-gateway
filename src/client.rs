use anyhow::{Context, Result, bail};
use reqwest::blocking::{Client, ClientBuilder};
use reqwest::cookie::Jar;
use scraper::{Html, Selector};
use std::sync::Arc;

pub struct GatewayClient {
    client: Client,
    base_url: String,
}

impl GatewayClient {
    pub fn new(host: &str) -> Result<Self> {
        let jar = Arc::new(Jar::default());
        let client = ClientBuilder::new()
            .cookie_provider(jar)
            .danger_accept_invalid_certs(true)
            .build()
            .context("Failed to build HTTP client")?;
        Ok(Self {
            client,
            base_url: format!("http://{host}"),
        })
    }

    pub fn get_page(&self, path: &str) -> Result<String> {
        let url = format!("{}{}", self.base_url, path);
        let resp = self.client.get(&url).send()
            .with_context(|| format!("GET {url} failed"))?;
        let status = resp.status();
        let body = resp.text().context("Failed to read response body")?;
        if !status.is_success() {
            bail!("HTTP {status} from {url}");
        }
        Ok(body)
    }

    pub fn post_form(&self, path: &str, fields: &[(&str, &str)]) -> Result<String> {
        let url = format!("{}{}", self.base_url, path);
        let resp = self.client.post(&url).form(fields).send()
            .with_context(|| format!("POST {url} failed"))?;
        let status = resp.status();
        let body = resp.text().context("Failed to read response body")?;
        if !status.is_success() {
            bail!("HTTP {status} from {url}");
        }
        Ok(body)
    }

    pub fn login(&self, password: &str) -> Result<()> {
        // Step 0: hit root to establish session cookie
        let _ = self.get_page("/");

        // Step 1: GET ippass.ha to get nonce
        let html = self.get_page("/cgi-bin/ippass.ha")
            .context("Failed to load login page")?;

        let nonce = extract_nonce(&html)
            .context("No nonce found on login page — already logged in or unexpected HTML")?;

        // Step 2: compute MD5(password + nonce)
        let hash_input = format!("{password}{nonce}");
        let hash = format!("{:x}", md5::compute(hash_input.as_bytes()));

        // Step 3: POST to login.ha
        let asterisks = "*".repeat(password.len());
        let fields = [
            ("nonce", nonce.as_str()),
            ("password", asterisks.as_str()),
            ("hashpassword", hash.as_str()),
            ("Continue", "Continue"),
        ];
        self.post_form("/cgi-bin/login.ha", &fields)
            .context("Login POST failed")?;

        Ok(())
    }
}

pub fn extract_nonce(html: &str) -> Option<String> {
    let doc = Html::parse_document(html);
    let sel = Selector::parse("input[name='nonce']").ok()?;
    doc.select(&sel).next()?.value().attr("value").map(str::to_string)
}

pub fn select_attr(doc: &Html, selector: &str, attr: &str) -> Option<String> {
    let sel = Selector::parse(selector).ok()?;
    doc.select(&sel).next()?.value().attr(attr).map(str::to_string)
}

pub fn selected_option_value(doc: &Html, select_selector: &str) -> Option<String> {
    let sel = Selector::parse(&format!("{select_selector} option[selected]")).ok()?;
    doc.select(&sel).next()?.value().attr("value").map(str::to_string)
}

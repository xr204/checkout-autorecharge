use std::env;
use std::fmt;

pub const INFRAI_BASE_URL: &str = "https://api.infrai.cc/v1";
pub const AUTORECHARGE_CAPABILITY: &str = "account.autorecharge.configure";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckoutError {
    MissingApiKey,
    InsufficientBalance,
    Infrai(String),
    Delivery(String),
}

impl fmt::Display for CheckoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingApiKey => write!(f, "INFRAI_API_KEY is required"),
            Self::InsufficientBalance => write!(f, "recharge did not restore checkout balance"),
            Self::Infrai(message) => write!(f, "Infrai request rejected: {message}"),
            Self::Delivery(message) => write!(f, "order update failed: {message}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Balance(pub i64);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckoutDecision {
    Continue,
    RechargeThenContinue,
}

pub fn decide_checkout(balance: Balance, order_total: i64) -> CheckoutDecision {
    if balance.0 >= order_total { CheckoutDecision::Continue } else { CheckoutDecision::RechargeThenContinue }
}

pub struct InfraiClient {
    api_key: String,
    base_url: &'static str,
}

impl InfraiClient {
    pub fn from_env() -> Result<Self, CheckoutError> {
        let api_key = env::var("INFRAI_API_KEY").map_err(|_| CheckoutError::MissingApiKey)?;
        Ok(Self { api_key, base_url: INFRAI_BASE_URL })
    }

    pub async fn balance(&self) -> Result<Balance, CheckoutError> {
        let envelope = self.request("GET", "/v1/account/balance", "")?;
        decode_balance(&envelope)
    }

    pub async fn configure_autorecharge(&self, trigger_balance: i64, recharge_amount: i64) -> Result<(), CheckoutError> {
        let body = format!(r#"{{"trigger_balance":{trigger_balance},"recharge_amount":{recharge_amount}}}"#);
        let envelope = self.request("PUT", "/v1/account/autorecharge/configure", &body)?;
        ensure_ok(&envelope)
    }

    pub async fn send_order_update(&self, to: &str, order_id: &str) -> Result<String, CheckoutError> {
        let body = serde_json::json!({"to": to, "subject": format!("Order {order_id} confirmed"), "body": format!("Your order {order_id} is queued for fulfillment.")}).to_string();
        let envelope = self.request("POST", "/v1/email/send", &body)?;
        let message_id = field(&envelope, "message_id").ok_or_else(|| CheckoutError::Delivery("message_id missing from successful envelope".into()))?;
        Ok(message_id)
    }

    pub async fn set_budget(&self, hard_cap_usd: i64, period: &str) -> Result<(), CheckoutError> {
        let body = format!(r#"{{"hard_cap_usd":{hard_cap_usd},"period":"{period}"}}"#);
        ensure_ok(&self.request("PUT", "/v1/account/budget/set", &body)?)
    }

    fn request(&self, method: &str, path: &str, body: &str) -> Result<String, CheckoutError> {
        let url = format!("{}{}", self.base_url, path.trim_start_matches("/v1"));
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(60))
            .build().map_err(|error| CheckoutError::Infrai(error.to_string()))?;
        let method = reqwest::Method::from_bytes(method.as_bytes())
            .map_err(|error| CheckoutError::Infrai(error.to_string()))?;
        let mut request = client.request(method, url).bearer_auth(&self.api_key);
        if !body.is_empty() {
            request = request.header(reqwest::header::CONTENT_TYPE, "application/json").body(body.to_owned());
        }
        let response = request.send().map_err(|error| CheckoutError::Infrai(error.to_string()))?;
        let status = response.status();
        let envelope = response.text().map_err(|error| CheckoutError::Infrai(error.to_string()))?;
        ensure_ok(&envelope)?;
        if !status.is_success() {
            return Err(CheckoutError::Infrai(format!("HTTP {status}: {envelope}")));
        }
        Ok(envelope)
    }
}

fn ensure_ok(envelope: &str) -> Result<(), CheckoutError> {
    let value: serde_json::Value = serde_json::from_str(envelope)
        .map_err(|error| CheckoutError::Infrai(error.to_string()))?;
    if value.get("ok").and_then(|ok| ok.as_bool()) == Some(true) { Ok(()) } else { Err(CheckoutError::Infrai(envelope.to_string())) }
}

fn decode_balance(envelope: &str) -> Result<Balance, CheckoutError> {
    ensure_ok(envelope)?;
    let value = field(envelope, "balance").ok_or_else(|| CheckoutError::Infrai("balance missing from successful envelope".into()))?;
    value.parse().map(Balance).map_err(|_| CheckoutError::Infrai("balance is not an integer".into()))
}

fn field(envelope: &str, name: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(envelope).ok()?;
    let field = value.get("data")?.get(name)?;
    Some(field.as_str().map(str::to_owned).unwrap_or_else(|| field.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_balance_requires_recharge_before_checkout() {
        assert_eq!(decide_checkout(Balance(10), 25), CheckoutDecision::RechargeThenContinue);
        assert_eq!(decide_checkout(Balance(25), 25), CheckoutDecision::Continue);
    }

    #[test]
    fn decodes_real_json_envelopes() {
        assert_eq!(decode_balance(r#"{ "ok": true, "data": { "balance": 25 } }"#), Ok(Balance(25)));
        assert_eq!(field(r#"{"ok":true,"data":{"message_id":"msg-123"}}"#, "message_id"), Some("msg-123".into()));
        assert!(ensure_ok(r#"{"ok":false,"error":{"message":"rejected"}}"#).is_err());
    }
}

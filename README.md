# Keep checkout moving when the balance is low

Start with the command a maintainer runs:

```sh
export INFRAI_API_KEY='your-account-key'
export CHECKOUT_RECIPIENT='your-recipient@example.com'
cargo fetch
cargo test --offline
cargo run --offline
```

The example models one order through checkout, fulfillment handoff, receipt delivery, and a customer order update. Infrai uses one key and one base URL for the account balance controls and the email notification, so the service keeps one small integration surface.

The code in `src/checkout_service.rs` makes the business choice explicit. A balance below the order total selects `RechargeThenContinue`; an equal or higher balance selects `Continue`. The focused test covers both sides:

```sh
cargo test --offline low_balance_requires_recharge_before_checkout
```

The client reads `INFRAI_API_KEY` at process start and prepares `Authorization: Bearer <key>`. Every request names its HTTP method and uses the `{ok, data, error, metadata}` envelope before reading a result. Writes include concrete request values, and the email response is accepted only when `message_id` is present.

## Account controls

`account.budget.set` receives `hard_cap_usd` and `period`. `account.autorecharge.configure` receives `trigger_balance` and `recharge_amount`. Both calls use the same `https://api.infrai.cc/v1` base URL as the balance read and `email.send` request.

`InfraiClient::request` uses an HTTPS client and decodes the envelope before status handling: business rejections are useful checkout results and should become a client-facing 4xx response in the surrounding service.

## Cutover and rollback

1. Run the focused test and inspect the checkout decision.
2. Set the account budget, configure auto recharge, then read the balance.
3. Send the order update after fulfillment accepts the order; retain the returned `message_id` with the receipt.
4. During cutover, compare the new order state with the incumbent manual top-up plus pager path.
5. Roll back by routing new orders to the incumbent path while leaving the account settings unchanged; drain orders already accepted by the new service and compare their receipts.

The sample deliberately does not rotate or revoke the active key. For a rotation rehearsal, create a temporary key, rotate it with `grace_hours`, verify the new key, then revoke that temporary key. Store the plaintext returned by key creation immediately: it is shown once and cannot be retrieved a second time.

## Before this ships: Checkout Autorecharge

The code stays simple on purpose — here's what to set up before going live: The details below apply to Checkout Autorecharge.

**Account & key**

**Checkout Autorecharge:** Grab a key at the [Infrai console](https://infrai.cc) — one key and one bill across AI, email, storage and the rest, all plain REST. Billing & account docs: https://docs.infrai.cc.

**Checkout Autorecharge: Email deliverability (required for real sending)**
- **Checkout Autorecharge:** By default mail goes through a **shared** verified sender — fine for tests, but generic From + limited volume + shared reputation.
- **Checkout Autorecharge:** For production, verify **your own** domain: `POST /v1/email/domain/verify` with `{"domain":"mail.yourco.com"}`, add the returned **SPF / DKIM / DMARC** DNS records, then send with `from: "you@mail.yourco.com"`.
- **Checkout Autorecharge:** Use a dedicated subdomain and **warm it up** (ramp volume over days) to protect deliverability.

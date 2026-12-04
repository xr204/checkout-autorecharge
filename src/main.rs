mod checkout_service;

use checkout_service::{decide_checkout, Balance, CheckoutDecision, InfraiClient};

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};
    fn no_op(_: *const ()) {}
    fn clone(_: *const ()) -> RawWaker { RawWaker::new(std::ptr::null(), &VTABLE) }
    static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, no_op, no_op, no_op);
    let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
    let mut context = Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop { if let Poll::Ready(value) = future.as_mut().poll(&mut context) { return value; } }
}

async fn checkout(order_id: &str, total: i64, recipient: &str) -> Result<String, checkout_service::CheckoutError> {
    let client = InfraiClient::from_env()?;
    client.set_budget(100, "monthly").await?;
    client.configure_autorecharge(20, 50).await?;
    let balance = client.balance().await?;
    match decide_checkout(balance, total) {
        CheckoutDecision::RechargeThenContinue => println!("{order_id}: recharge is configured; retry checkout after the balance event"),
        CheckoutDecision::Continue => println!("{order_id}: fulfillment can start"),
    }
    client.send_order_update(recipient, order_id).await
}

fn main() {
    let recipient = std::env::var("CHECKOUT_RECIPIENT").expect("CHECKOUT_RECIPIENT is required");
    let result = block_on(checkout("order-1042", 25, &recipient));
    match result { Ok(message_id) => println!("receipt queued: {message_id}"), Err(error) => eprintln!("checkout rejected: {error}") }
}

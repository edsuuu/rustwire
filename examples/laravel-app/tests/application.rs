use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

fn create_application() -> Application {
    laravel_app::DemoApplication::configure().for_testing(env!("CARGO_MANIFEST_DIR")).create()
}

fn read_attribute(html: &str, name: &str) -> String {
    let value = html.split_once(&format!("{name}=\"")).expect("the attribute").1.split_once('"').unwrap().0;
    value.replace("&quot;", "\"").replace("&amp;", "&")
}

/// GETs `path`: the response (for its cookies), the snapshot and the CSRF token.
async fn open_page(application: &Application, path: &str) -> (TestResponse, String, String) {
    let page = application.get(path).await;
    page.assert_status(200);
    let html = page.text();
    let (snapshot, token) = (read_attribute(&html, "rw:snapshot"), read_attribute(&html, "data-rw-csrf"));
    assert!(!token.is_empty(), "the session's CSRF token is handed to the page");
    (page, snapshot, token)
}

async fn post_update(
    application: &Application,
    path: &str,
    page: &TestResponse,
    token: &str,
    component: Value,
) -> Value {
    let response = application
        .post(path)
        .with_cookies_from(page)
        .header("X-RW", "1")
        .header("X-CSRF-TOKEN", token)
        .json(json!({ "v": 1, "components": [component] }))
        .await;
    response.assert_status(200);
    response.json()["components"][0].clone()
}

#[laravel::test(app = create_application)]
async fn the_counter_counts(application: Application) {
    let (page, snapshot, token) = open_page(&application, "/counter?count=4").await;
    let component = json!({ "snapshot": snapshot, "calls": [{ "m": "increment" }] });
    let reply = post_update(&application, "/counter?count=4", &page, &token, component).await;
    assert!(reply["html"].as_str().unwrap().contains("<output>5</output>"));
    assert_eq!(reply["query"], json!({ "count": "5" }));
}

#[laravel::test(app = create_application)]
async fn the_contact_form_validates(application: Application) {
    let (page, snapshot, token) = open_page(&application, "/contact").await;

    let component = json!({ "snapshot": snapshot, "updates": [["email", "nope"]] });
    let reply = post_update(&application, "/contact", &page, &token, component).await;
    assert_eq!(reply["html"].as_str().unwrap().matches("class=\"error\"").count(), 1);

    let component = json!({ "snapshot": reply["snapshot"], "calls": [{ "m": "send" }] });
    let reply = post_update(&application, "/contact", &page, &token, component).await;
    assert_eq!(reply["html"].as_str().unwrap().matches("class=\"error\"").count(), 3);

    let updates = json!([["name", "Taylor"], ["email", "taylor@example.com"], ["message", "Hello"]]);
    let component = json!({ "snapshot": reply["snapshot"], "updates": updates, "calls": [{ "m": "send" }] });
    let reply = post_update(&application, "/contact", &page, &token, component).await;
    let html = reply["html"].as_str().unwrap();
    assert!(html.contains("Message sent.") && !html.contains("class=\"error\""), "{html}");
}

#[laravel::test(app = create_application)]
async fn framework_statuses_and_assets(application: Application) {
    let (page, snapshot, token) = open_page(&application, "/counter").await;
    application
        .post("/counter")
        .with_cookies_from(&page)
        .header("X-CSRF-TOKEN", &token)
        .json(json!({ "v": 1, "components": [{ "snapshot": snapshot }] }))
        .await
        .assert_status(403);
    application.get("/vendor/rust-wire/rw.js").await.assert_status(200);
    application
        .get("/vendor/rust-wire/rust_wire_client_bg.wasm")
        .await
        .assert_header("content-type", "application/wasm");
}

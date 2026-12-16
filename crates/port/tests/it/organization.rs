//! `api/openapi/organization.yaml` through the real router. Each test that
//! covers a scenario of `features/organizations.feature` says so.
use serde_json::json;

use crate::club::{Club, each};

fn rename(id: &str, name: &str) -> serde_json::Value {
    json!({ "data": { "type": "organizations", "id": id, "attributes": { "name": name } } })
}

// scenario: organizations / Registro una organización
#[tokio::test]
async fn whoever_registers_an_organization_manages_it() {
    let c = Club::new();
    let ana = c.person("member").await;
    let id = c.register(&ana, "  Vecinas de Romanillos ").await;
    let read = c.get(&ana, &format!("/organizations/{id}")).await.ok();
    assert_eq!(read["data"]["attributes"]["name"], "Vecinas de Romanillos");
    assert_eq!(read["data"]["attributes"]["role"], "manager");
    let list = c.get(&ana, "/organizations").await.ok();
    assert_eq!(list["data"], json!([read["data"]]));

    let again = c.post(&ana, "/organizations", rename(&id, "Otra")).await;
    assert_eq!(
        again.refusal(),
        (409, "organization-already-exists", "/data/id")
    );
}

// scenario: organizations / Una organización ajena no existe para mí
#[tokio::test]
async fn an_organization_of_others_does_not_exist() {
    let c = Club::new();
    let (ana, bea) = (c.person("member").await, c.person("member").await);
    let id = c.register(&ana, "Club de ajedrez").await;
    let path = format!("/organizations/{id}");
    let missing = (404, "organization-not-found", "");
    assert_eq!(c.get(&bea, &path).await.refusal(), missing);
    let renamed = c.patch(&bea, &path, rename(&id, "Mía")).await;
    assert_eq!(renamed.refusal(), missing);
    assert_eq!(c.get(&bea, "/organizations").await.ok()["data"], json!([]));

    // An administrator of the installation manages them all.
    let admin = c.person("admin").await;
    let seen = c.get(&admin, &path).await.ok();
    assert_eq!(seen["data"]["attributes"]["role"], "manager");
    c.patch(&admin, &path, rename(&id, "Ajedrez")).await.ok();
}

// scenario: organizations / Le cambio el nombre a una organización
#[tokio::test]
async fn a_manager_renames_it_for_everyone() {
    let c = Club::new();
    let (ana, bea) = (c.person("member").await, c.person("member").await);
    let id = c.register(&ana, "Vecinas").await;
    c.join(&ana, &id, &bea).await;
    c.tick();
    let path = format!("/organizations/{id}");
    let saved = c.patch(&ana, &path, rename(&id, "Vecinas de Romanillos"));
    assert_eq!(saved.await.ok(), c.get(&ana, &path).await.ok());
    let list = c.get(&bea, "/organizations").await.ok();
    assert_eq!(each(&list, "name"), ["Vecinas de Romanillos"]);
    assert_eq!(each(&list, "role"), ["member"]);

    let empty = c.patch(&ana, &path, rename(&id, "  ")).await;
    assert_eq!(
        empty.refusal(),
        (400, "organization-name-required", "/data/attributes/name")
    );
}

//! `api/openapi/membership.yaml` through the real router.
use serde_json::json;

use crate::club::{Club, each, membership};

// scenario: organizations / Añado a alguien que ya tiene cuenta
#[tokio::test]
async fn a_manager_adds_someone_by_their_email() {
    let c = Club::new();
    let (ana, bea) = (c.person("member").await, c.person("member").await);
    let org = c.register(&ana, "Vecinas").await;
    c.tick();
    let body = membership(&org, &bea.email.to_uppercase(), "member");
    let made = c.post(&ana, "/memberships", body).await;
    let location = made.location.clone().unwrap();
    let made = made.ok();
    let path = location.strip_prefix("/api").unwrap();
    assert_eq!(made, c.get(&ana, path).await.ok());
    assert_eq!(made["data"]["attributes"]["email"], bea.email.as_str());
    assert_eq!(
        made["data"]["relationships"]["organization"]["data"],
        json!({ "type": "organizations", "id": org })
    );
    let list = format!("/memberships?filter%5Borganization%5D={org}");
    let list = c.get(&bea, &list).await.ok();
    assert_eq!(each(&list, "role"), ["member", "manager"]);
    let beas = c.get(&bea, "/organizations").await.ok();
    assert_eq!(each(&beas, "name"), ["Vecinas"]);
}

// scenario: organizations / No puedo añadir a quien no tiene cuenta
// scenario: organizations / Nadie está dos veces en una organización
#[tokio::test]
async fn who_cannot_be_added_is_said_at_the_email() {
    let c = Club::new();
    let (ana, bea) = (c.person("member").await, c.person("member").await);
    let org = c.register(&ana, "Vecinas").await;
    c.join(&ana, &org, &bea).await;
    let at = "/data/attributes/email";
    for (email, refusal) in [
        ("nadie@starter.test", (400, "person-unknown", at)),
        ("no es un correo", (400, "person-unknown", at)),
        (bea.email.as_str(), (409, "already-a-member", at)),
    ] {
        let answer = c.post(&ana, "/memberships", membership(&org, email, "member"));
        assert_eq!(answer.await.refusal(), refusal, "{email}");
    }
}

/// What the client says in `relationships` is checked as the rest is.
#[tokio::test]
async fn the_organization_of_a_membership_is_required_and_must_exist() {
    let c = Club::new();
    let (ana, bea) = (c.person("member").await, c.person("member").await);
    let theirs = c.register(&bea, "De Bea").await;
    let answer = c.post(
        &ana,
        "/memberships",
        membership(&theirs, &ana.email, "manager"),
    );
    assert_eq!(
        answer.await.refusal(),
        (
            404,
            "organization-not-found",
            "/data/relationships/organization/data"
        )
    );
    let mut body = membership(&theirs, &ana.email, "member");
    body["data"]
        .as_object_mut()
        .unwrap()
        .remove("relationships");
    let answer = c.post(&ana, "/memberships", body).await;
    assert_eq!(answer.refusal(), (400, "invalid-request", "/data"));
    let unfiltered = c.get(&ana, "/memberships").await;
    assert_eq!(
        unfiltered.refusal(),
        (400, "invalid-request", "filter[organization]")
    );
}

// scenario: organizations / Solo las gestoras cambian la organización y a sus miembros
#[tokio::test]
async fn a_plain_member_changes_nothing() {
    let c = Club::new();
    let (ana, bea, carla) = (
        c.person("member").await,
        c.person("member").await,
        c.person("member").await,
    );
    let org = c.register(&ana, "Vecinas").await;
    let beas = c.join(&ana, &org, &bea).await;
    let carlas = c.join(&ana, &org, &carla).await;
    let path = format!("/organizations/{org}");
    let name = json!({ "data": {
        "type": "organizations", "id": org, "attributes": { "name": "De Bea" },
    } });
    for answer in [
        c.patch(&bea, &path, name).await,
        // Nor do they learn whether an email has an account.
        c.post(&bea, "/memberships", membership(&org, "x@x.es", "member"))
            .await,
        c.act(&bea, &format!("/memberships/{beas}/promote")).await,
        c.delete(&bea, &format!("/memberships/{carlas}")).await,
    ] {
        assert_eq!(answer.refusal(), (403, "managers-only", ""));
    }
}

// scenario: organizations / Hago gestora a otra persona
#[tokio::test]
async fn managing_can_be_handed_over() {
    let c = Club::new();
    let (ana, bea) = (c.person("member").await, c.person("member").await);
    let org = c.register(&ana, "Vecinas").await;
    let beas = c.join(&ana, &org, &bea).await;
    let list = format!("/memberships?filter%5Borganization%5D={org}");
    let all = c.get(&ana, &list).await.ok();
    let mine = all["data"].as_array().unwrap().iter();
    let mut mine = mine.filter(|m| m["id"] != beas.as_str());
    let mine = mine.next().unwrap()["id"].as_str().unwrap();

    let demote = format!("/memberships/{mine}/demote");
    let alone = c.act(&ana, &demote).await;
    assert_eq!(alone.refusal(), (409, "last-manager", ""));
    let gone = c.delete(&ana, &format!("/memberships/{mine}")).await;
    assert_eq!(gone.refusal(), (409, "last-manager", ""));

    let promoted = c.act(&ana, &format!("/memberships/{beas}/promote")).await;
    assert_eq!(promoted.ok()["data"]["attributes"]["role"], "manager");
    let demoted = c.act(&ana, &demote).await.ok();
    assert_eq!(demoted["data"]["attributes"]["role"], "member");
    assert_eq!(
        c.delete(&ana, &format!("/memberships/{mine}")).await.status,
        204
    );
    let missing = c.get(&ana, &format!("/memberships/{mine}")).await;
    assert_eq!(missing.refusal(), (404, "membership-not-found", ""));
}

// scenario: organizations / Quien se va deja libres sus plazas
#[tokio::test]
async fn leaving_releases_places_and_leadership() {
    let c = Club::new();
    let (ana, bea) = (c.person("member").await, c.person("member").await);
    let org = c.register(&ana, "Vecinas").await;
    let beas = c.join(&ana, &org, &bea).await;
    let trip = c.activity(&ana, &org, "Excursión", 1).await;
    let workshop = c.activity(&ana, &org, "Taller", 5).await;
    c.sign_up(&bea, &trip).await.ok();
    let lead = json!({ "data": {
        "type": "activities",
        "id": workshop,
        "relationships": { "leader": { "data": { "type": "memberships", "id": beas } } },
    } });
    c.patch(&ana, &format!("/activities/{workshop}"), lead)
        .await
        .ok();

    c.delete(&bea, &format!("/memberships/{beas}")).await;
    assert_eq!(c.get(&bea, "/sign-ups").await.ok()["data"], json!([]));
    c.deliver_events().await;
    let trip = c.get(&ana, &format!("/activities/{trip}")).await.ok();
    assert_eq!(trip["data"]["attributes"]["placesTaken"], 0);
    let workshop = format!("/activities/{workshop}?include=leader");
    let workshop = c.get(&ana, &workshop).await.ok();
    assert_eq!(
        workshop["data"]["relationships"]["leader"]["data"],
        json!(null)
    );
    assert_eq!(workshop["included"], json!([]));
}

//! `api/openapi/sign_up.yaml` through the real router.
use serde_json::json;

use crate::club::{Club, each, sign_up};

// scenario: activities / Me apunto a una actividad
// scenario: activities / No me apunto dos veces a la misma actividad
#[tokio::test]
async fn signing_up_names_the_activity_and_takes_a_place() {
    let c = Club::new();
    let (ana, bea) = (c.person("member").await, c.person("member").await);
    let org = c.register(&ana, "Vecinas").await;
    let beas = c.join(&ana, &org, &bea).await;
    let trip = c.activity(&ana, &org, "Excursión", 3).await;
    let made = c.sign_up(&bea, &trip).await;
    let path = made.location.clone().unwrap();
    let made = made.ok();
    let read = c.get(&bea, path.strip_prefix("/api").unwrap()).await.ok();
    assert_eq!(made, read);
    assert_eq!(
        made["data"]["relationships"],
        json!({
            "activity": { "data": { "type": "activities", "id": trip } },
            "participant": { "data": { "type": "memberships", "id": beas } },
        })
    );

    let mine = c.get(&bea, "/sign-ups?include=activity").await.ok();
    assert_eq!(mine["data"], json!([made["data"]]));
    assert_eq!(mine["included"][0]["attributes"]["title"], "Excursión");
    assert_eq!(mine["included"][0]["attributes"]["placesTaken"], 1);

    let again = c.sign_up(&bea, &trip).await;
    let at = "/data/relationships/activity/data";
    assert_eq!(again.refusal(), (409, "already-signed-up", at));
}

/// The resource is all relationships: the client says which activity.
#[tokio::test]
async fn what_a_sign_up_cannot_say_is_refused() {
    let c = Club::new();
    let (ana, bea) = (c.person("member").await, c.person("member").await);
    let org = c.register(&ana, "Vecinas").await;
    let trip = c.activity(&ana, &org, "Excursión", 3).await;
    let at = "/data/relationships/activity/data";
    // Not in the organization: the activity does not exist.
    let outside = c.sign_up(&bea, &trip).await;
    assert_eq!(outside.refusal(), (404, "activity-not-found", at));
    let admin = c.person("admin").await;
    let no_member = c.sign_up(&admin, &trip).await;
    assert_eq!(no_member.refusal(), (403, "members-only", ""));

    let mut for_another = sign_up(&trip);
    for_another["data"]["relationships"]["participant"] = json!({ "data": null });
    let answer = c.post(&ana, "/sign-ups", for_another).await;
    assert_eq!(
        answer.refusal(),
        (403, "read-only-member", "/data/relationships/participant")
    );
    let mut many = sign_up(&trip);
    let one = many["data"]["relationships"]["activity"]["data"].clone();
    many["data"]["relationships"]["activity"]["data"] = json!([one]);
    let answer = c.post(&ana, "/sign-ups", many).await;
    assert_eq!(
        answer.refusal(),
        (400, "invalid-request", "/data/relationships/activity/data")
    );
    let mut none = sign_up(&trip);
    none["data"]["relationships"] = json!({});
    let answer = c.post(&ana, "/sign-ups", none).await;
    assert_eq!(
        answer.refusal(),
        (400, "invalid-request", "/data/relationships")
    );
}

// scenario: activities / Me borro de una actividad y mi plaza queda libre
#[tokio::test]
async fn cancelling_a_sign_up_frees_the_place() {
    let c = Club::new();
    let (ana, bea) = (c.person("member").await, c.person("member").await);
    let org = c.register(&ana, "Vecinas").await;
    let beas = c.join(&ana, &org, &bea).await;
    let trip = c.activity(&ana, &org, "Excursión", 1).await;
    let made = c.sign_up(&bea, &trip).await.ok();
    let at = "/data/relationships/activity/data";
    let full = c.sign_up(&ana, &trip).await;
    assert_eq!(full.refusal(), (409, "activity-full", at));

    let id = made["data"]["id"].as_str().unwrap();
    let cancel = format!("/sign-ups/{id}/cancel");
    let cancelled = c.act(&bea, &cancel).await.ok();
    assert_eq!(cancelled["data"]["attributes"]["state"], "cancelled");
    let again = c.act(&bea, &cancel).await;
    assert_eq!(again.refusal(), (409, "sign-up-cancelled", ""));
    c.tick();
    let anas = c.sign_up(&ana, &trip).await.ok();
    let anas = anas["data"]["id"].as_str().unwrap();

    // The manager sees everyone's; Bea only her own.
    let list = format!("/sign-ups?filter%5Bactivity%5D={trip}&include=activity,participant");
    let all = c.get(&ana, &list).await.ok();
    assert_eq!(each(&all, "state"), ["confirmed", "cancelled"]);
    let included = all["included"].as_array().unwrap();
    let kinds: Vec<_> = included
        .iter()
        .map(|r| r["type"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["activities", "memberships", "memberships"]);
    assert!(included.iter().any(|r| r["id"] == beas.as_str()));
    assert_eq!(each(&c.get(&bea, &list).await.ok(), "state"), ["cancelled"]);
    let missing = (404, "sign-up-not-found", "");
    let path = format!("/sign-ups/{anas}");
    assert_eq!(c.get(&bea, &path).await.refusal(), missing);
    assert_eq!(
        c.act(&bea, &format!("{path}/cancel")).await.refusal(),
        missing
    );
}

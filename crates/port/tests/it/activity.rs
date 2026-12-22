//! `api/openapi/activity.yaml` through the real router. Each test that covers
//! a scenario of `features/activities.feature` says so.
use serde_json::{Value, json};

use crate::club::{Club, Person, activity, each};

fn change(id: &str, attributes: &Value) -> Value {
    json!({ "data": { "type": "activities", "id": id, "attributes": attributes } })
}

fn lead(id: &str, leader: &Value) -> Value {
    json!({ "data": {
        "type": "activities", "id": id, "relationships": { "leader": { "data": leader } },
    } })
}

/// An organization of Ana's where Bea is a member.
async fn vecinas(c: &Club) -> (Person, Person, String, String) {
    let (ana, bea) = (c.person("member").await, c.person("member").await);
    let org = c.register(&ana, "Vecinas").await;
    let beas = c.join(&ana, &org, &bea).await;
    (ana, bea, org, beas)
}

// scenario: activities / Preparo una actividad y la publico
// scenario: activities / Un borrador solo lo ven las gestoras
#[tokio::test]
async fn an_activity_is_a_draft_until_it_is_published() {
    let c = Club::new();
    let (ana, bea, org, _) = vecinas(&c).await;
    let body = activity(&org, "Excursión a la laguna", &c.in_hours(24), 12);
    let made = c.post(&ana, "/activities", body.clone()).await;
    let path = made.location.clone().unwrap();
    let path = path.strip_prefix("/api").unwrap();
    let made = made.ok();
    assert_eq!(made, c.get(&ana, path).await.ok());
    let attributes = &made["data"]["attributes"];
    assert_eq!(attributes["state"], "draft");
    assert_eq!(attributes["endsAt"], json!(null), "empty, and present");
    assert_eq!(
        made["data"]["relationships"]["leader"],
        json!({ "data": null })
    );

    let missing = (404, "activity-not-found", "");
    assert_eq!(c.get(&bea, path).await.refusal(), missing);
    let list = format!("/activities?filter%5Borganization%5D={org}");
    assert_eq!(c.get(&bea, &list).await.ok()["data"], json!([]));
    let publish = format!("{path}/publish");
    assert_eq!(c.act(&bea, &publish).await.refusal(), missing);

    let published = c.act(&ana, &publish).await.ok();
    assert_eq!(published["data"]["attributes"]["state"], "published");
    assert_eq!(published, c.get(&bea, path).await.ok());
    let again = c.act(&ana, &publish).await;
    assert_eq!(again.refusal(), (409, "activity-not-draft", ""));
    let twin = c.post(&ana, "/activities", body).await;
    assert_eq!(twin.refusal(), (409, "activity-already-exists", "/data/id"));
    let body = activity(&org, "De Bea", &c.in_hours(24), 12);
    let beas = c.post(&bea, "/activities", body).await;
    assert_eq!(beas.refusal(), (403, "managers-only", ""));
}

#[tokio::test]
async fn every_wrong_value_is_said_where_it_is() {
    let c = Club::new();
    let (ana, _, org, _) = vecinas(&c).await;
    let mut body = activity(&org, " ", "0001-01-01T00:00:00Z", 0);
    let answer = c.post(&ana, "/activities", body.clone()).await;
    let errors = answer.body["errors"].as_array().unwrap().iter();
    let said: Vec<_> = errors
        .map(|e| {
            (
                e["code"].as_str().unwrap(),
                e["source"]["pointer"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        said,
        [
            ("activity-title-required", "/data/attributes/title"),
            ("activity-places-invalid", "/data/attributes/places"),
            ("activity-date-invalid", "/data/attributes/startsAt"),
        ]
    );

    body["data"]["attributes"] = json!({
        "title": "Taller", "places": 3,
        "startsAt": c.in_hours(24), "endsAt": c.in_hours(23),
    });
    let backwards = c.post(&ana, "/activities", body).await;
    assert_eq!(
        backwards.refusal(),
        (400, "activity-ends-before-start", "/data/attributes/endsAt")
    );
}

/// Absent keeps it, `null` empties it, a value changes it.
#[tokio::test]
async fn an_edit_tells_absent_from_null() {
    let c = Club::new();
    let (ana, bea, org, _) = vecinas(&c).await;
    let id = c.activity(&ana, &org, "Taller", 2).await;
    let path = format!("/activities/{id}");
    let ends = c.in_hours(26);
    for (sent, title, ends_at) in [
        (json!({ "endsAt": ends }), "Taller", json!(ends)),
        (json!({ "title": "Curso" }), "Curso", json!(ends)),
        (json!({ "endsAt": null }), "Curso", json!(null)),
    ] {
        let saved = c.patch(&ana, &path, change(&id, &sent)).await.ok();
        let now = &saved["data"]["attributes"];
        assert_eq!((&now["title"], &now["endsAt"]), (&json!(title), &ends_at));
    }
    let null_title = c.patch(&ana, &path, change(&id, &json!({ "title": null })));
    assert_eq!(
        null_title.await.refusal(),
        (400, "invalid-request", "/data/attributes/title")
    );

    let later = json!({ "endsAt": c.in_hours(25) });
    c.patch(&ana, &path, change(&id, &later)).await.ok();
    let start = json!({ "startsAt": c.in_hours(48) });
    let passed = c.patch(&ana, &path, change(&id, &start)).await;
    assert_eq!(
        passed.refusal(),
        (
            400,
            "activity-ends-before-start",
            "/data/attributes/startsAt"
        )
    );

    c.sign_up(&ana, &id).await.ok();
    c.sign_up(&bea, &id).await.ok();
    let fewer = c
        .patch(&ana, &path, change(&id, &json!({ "places": 1 })))
        .await;
    assert_eq!(
        fewer.refusal(),
        (409, "activity-places-taken", "/data/attributes/places")
    );
    assert_eq!(fewer.body["errors"][0]["meta"], json!({ "taken": 2 }));
    for read_only in ["state", "placesTaken"] {
        let at = format!("/data/attributes/{read_only}");
        let sent = c.patch(&ana, &path, change(&id, &json!({ read_only: "x" })));
        let answer = sent.await;
        assert_eq!(answer.refusal(), (403, "read-only-member", at.as_str()));
    }
}

// scenario: activities / Pongo y quito a la persona responsable
// scenario: activities / La responsable es alguien de la organización
#[tokio::test]
async fn the_leader_is_set_and_emptied_and_belongs_to_the_organization() {
    let c = Club::new();
    let (ana, bea, org, beas) = vecinas(&c).await;
    let id = c.activity(&ana, &org, "Taller", 2).await;
    let path = format!("/activities/{id}");
    let bea_leads = json!({ "type": "memberships", "id": beas });
    c.patch(&ana, &path, lead(&id, &bea_leads)).await.ok();
    let read = c.get(&bea, &format!("{path}?include=leader")).await.ok();
    assert_eq!(read["data"]["relationships"]["leader"]["data"], bea_leads);
    assert_eq!(read["included"][0]["id"], beas.as_str());
    assert_eq!(
        read["included"][0]["attributes"]["email"],
        bea.email.as_str()
    );
    let plain = c.get(&bea, &path).await.ok();
    assert_eq!(plain.get("included"), None, "only when it is asked for");

    // A change of something else leaves the leader alone.
    let title = change(&id, &json!({ "title": "Curso" }));
    let saved = c.patch(&ana, &path, title).await.ok();
    assert_eq!(saved["data"]["relationships"]["leader"]["data"], bea_leads);

    let (carla, _, _, strangers) = vecinas(&c).await;
    let at = "/data/relationships/leader/data";
    let unknown = (400, "activity-leader-unknown", at);
    let stranger = json!({ "type": "memberships", "id": strangers });
    let answer = c.patch(&ana, &path, lead(&id, &stranger)).await;
    assert_eq!(answer.refusal(), unknown);
    let mut body = activity(&org, "Otro", &c.in_hours(24), 2);
    body["data"]["relationships"]["leader"] = json!({ "data": stranger });
    let answer = c.post(&ana, "/activities", body).await;
    assert_eq!(answer.refusal(), unknown);
    let wrong_type = json!({ "type": "users", "id": beas });
    let answer = c.patch(&ana, &path, lead(&id, &wrong_type)).await;
    assert_eq!(
        answer.refusal(),
        (
            400,
            "invalid-request",
            "/data/relationships/leader/data/type"
        )
    );
    let moved = json!({ "data": {
        "type": "activities", "id": id,
        "relationships": { "organization": { "data": { "type": "organizations", "id": org } } },
    } });
    let answer = c.patch(&ana, &path, moved).await;
    assert_eq!(
        answer.refusal(),
        (403, "read-only-member", "/data/relationships/organization")
    );
    let outside = c.patch(&carla, &path, lead(&id, &json!(null))).await;
    assert_eq!(outside.refusal(), (404, "activity-not-found", ""));

    let emptied = c.patch(&ana, &path, lead(&id, &json!(null))).await.ok();
    assert_eq!(
        emptied["data"]["relationships"]["leader"]["data"],
        json!(null)
    );
}

// scenario: activities / Veo las actividades por fecha o por título
// scenario: activities / Veo solo las actividades de un estado
#[tokio::test]
async fn the_list_is_ordered_filtered_and_followed_by_its_links() {
    let c = Club::new();
    let (ana, _, org, _) = vecinas(&c).await;
    let mut ids = Vec::new();
    for (title, hours) in [("Óperas", 3), ("zumba", 1), ("Ajedrez", 2)] {
        let body = activity(&org, title, &c.in_hours(hours), 5);
        ids.push(body["data"]["id"].as_str().unwrap().to_owned());
        c.post(&ana, "/activities", body).await.ok();
    }
    let list = format!("/activities?filter%5Borganization%5D={org}");
    for (sort, expected) in [
        ("", ["zumba", "Ajedrez", "Óperas"]),
        ("&sort=-startsAt", ["Óperas", "Ajedrez", "zumba"]),
        ("&sort=title", ["Ajedrez", "Óperas", "zumba"]),
        ("&sort=-title", ["zumba", "Óperas", "Ajedrez"]),
    ] {
        // One at a time, only by following `links.next` as it comes.
        let mut next = format!("{list}{sort}&page%5Bsize%5D=1&include=leader");
        let mut seen = Vec::new();
        loop {
            let page = c.get(&ana, &next).await.ok();
            assert_eq!(page["included"], json!([]), "the link keeps `include`");
            seen.extend(each(&page, "title").into_iter().map(str::to_owned));
            match page["links"]["next"].as_str() {
                Some(link) => link.strip_prefix("/api").unwrap().clone_into(&mut next),
                None => break,
            }
        }
        assert_eq!(seen, expected, "{sort}");
    }

    let reason = json!({ "meta": { "reason": "Llueve" } });
    c.post(&ana, &format!("/activities/{}/cancel", ids[0]), reason)
        .await
        .ok();
    let cancelled = format!("{list}&filter%5Bstate%5D=cancelled");
    let cancelled = c.get(&ana, &cancelled).await.ok();
    assert_eq!(each(&cancelled, "title"), ["Óperas"]);

    for (wrong, parameter) in [
        ("&sort=places", "sort"),
        // {"Time": "9999-12-31T23:59:59-23:59"}, which has no UTC form.
        (
            "&sort=startsAt&page%5Bafter%5D=eyJzb3J0Ijoic3RhcnRzQXQiLCJrZXkiOnsiVGltZSI6Ijk5OTktMTItMzFUMjM6NTk6NTktMjM6NTkifSwiaWQiOiIwMTliMDAwMC0wMDAwLTcwMDAtODAwMC0wMDAwMDAwMDAwMDAifQ",
            "page[after]",
        ),
        ("&include=participants", "include"),
        ("&filter%5Bstate%5D=lost", "filter[state]"),
        ("&filter%5Bcolour%5D=red", "filter[colour]"),
    ] {
        let answer = c.get(&ana, &format!("{list}{wrong}")).await;
        assert_eq!(answer.refusal(), (400, "invalid-request", parameter));
    }
}

// scenario: activities / Cancelo una actividad diciendo el motivo
#[tokio::test]
async fn cancelling_needs_a_reason_that_everyone_sees() {
    let c = Club::new();
    let (ana, bea, org, _) = vecinas(&c).await;
    let id = c.activity(&ana, &org, "Excursión", 2).await;
    let cancel = format!("/activities/{id}/cancel");
    let reason = |reason: &str| json!({ "meta": { "reason": reason } });
    let empty = c.post(&ana, &cancel, reason(" ")).await;
    assert_eq!(
        empty.refusal(),
        (400, "activity-reason-required", "/meta/reason")
    );
    assert_eq!(c.act(&ana, &cancel).await.status / 100, 4);
    let beas = c.post(&bea, &cancel, reason("No me apetece")).await;
    assert_eq!(beas.refusal(), (403, "managers-only", ""));

    c.post(&ana, &cancel, reason("Hay aviso de tormenta"))
        .await
        .ok();
    let read = c.get(&bea, &format!("/activities/{id}")).await.ok();
    let attributes = &read["data"]["attributes"];
    assert_eq!(attributes["state"], "cancelled");
    assert_eq!(attributes["cancellationReason"], "Hay aviso de tormenta");
    let late = c.sign_up(&bea, &id).await;
    assert_eq!(
        late.refusal(),
        (409, "activity-closed", "/data/relationships/activity/data")
    );
}

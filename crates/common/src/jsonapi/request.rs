//! What a route reads: a document with one resource object.
use std::{fmt::Display, str::FromStr};

use axum::{
    body::Bytes,
    extract::{FromRequest, Request},
    http::{StatusCode, header::CONTENT_TYPE},
    response::IntoResponse as _,
};
use serde::{Deserialize, Deserializer, de::DeserializeOwned};
use serde_json::{Map, Value};
use serde_path_to_error::{Path, Segment};

use super::{ResourceType, negotiation::is_jsonapi};
use crate::error::ApiError;

/// Extractor for a request body, the last argument of a handler: 415 for
/// another media type, 413 for too many bytes, 400 for anything that is not
/// `{"data": {...}}`. Then `create` or `update` says what must be in it.
#[derive(Debug)]
pub struct RequestDocument {
    /// The resource object, still untyped: a wrong `type` is a conflict and
    /// not a parse error, so it has to be read before the rest.
    data: Map<String, Value>,
}

impl<S: Send + Sync> FromRequest<S> for RequestDocument {
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self, ApiError> {
        match read(request, state).await? {
            Value::Object(mut document) => match document.remove("data") {
                Some(Value::Object(data)) => Ok(Self { data }),
                Some(_) => Err(ApiError::invalid_request("not a resource object").at("/data")),
                None => Err(ApiError::invalid_request("no `data`").at("")),
            },
            _ => Err(ApiError::invalid_request("not a document").at("")),
        }
    }
}

/// The body as JSON: 415 for another media type, 413 for too many bytes.
async fn read<S: Send + Sync>(request: Request, state: &S) -> Result<Value, ApiError> {
    let content_type = request.headers().get(CONTENT_TYPE);
    if !content_type.is_some_and(|value| value.to_str().is_ok_and(is_jsonapi)) {
        return Err(ApiError::plain(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "unsupported-media-type",
            "the body must be application/vnd.api+json, without parameters",
        ));
    }
    let bytes = Bytes::from_request(request, state).await.map_err(|e| {
        if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
            return ApiError::plain(
                StatusCode::PAYLOAD_TOO_LARGE,
                "request-too-large",
                "the body has too many bytes",
            );
        }
        tracing::debug!(response = ?e.into_response(), "unreadable body");
        ApiError::invalid_request("unreadable body")
    })?;
    serde_json::from_slice(&bytes).map_err(ApiError::invalid_request)
}

impl RequestDocument {
    /// The body of a `POST` to a collection: the id the client chose and the
    /// attributes of the new resource.
    pub fn create<Id, A>(self, kind: &ResourceType) -> Result<(Id, A), ApiError>
    where
        Id: FromStr<Err: Display>,
        A: DeserializeOwned,
    {
        self.check_type(kind)?;
        let id = self
            .text("id")?
            .parse()
            .map_err(|e| ApiError::invalid_request(e).at("/data/id"))?;
        Ok((id, self.attributes(kind)?))
    }

    /// The body of a `PATCH` to the resource `id`. Every attribute of `A` is
    /// optional (`#[serde(default, deserialize_with = "jsonapi::present")]`):
    /// what the client leaves out keeps its value.
    pub fn update<A>(self, kind: &ResourceType, id: impl Display) -> Result<A, ApiError>
    where
        A: DeserializeOwned,
    {
        self.check_type(kind)?;
        if self.text("id")? != id.to_string() {
            return Err(mismatch().at("/data/id"));
        }
        self.attributes(kind)
    }

    fn check_type(&self, kind: &ResourceType) -> Result<(), ApiError> {
        if self.text("type")? == kind.name {
            Ok(())
        } else {
            Err(mismatch().at("/data/type"))
        }
    }

    fn text(&self, member: &str) -> Result<&str, ApiError> {
        match self.data.get(member) {
            Some(Value::String(text)) => Ok(text),
            Some(_) => Err(ApiError::invalid_request("not a string").at(format!("/data/{member}"))),
            None => Err(ApiError::invalid_request("missing member").at("/data")),
        }
    }

    /// Take the relationships out, for an endpoint where the client sets the
    /// ones `named`. Call it before `create` or `update`: whatever is still
    /// there is refused by them.
    pub fn relationships(
        &mut self,
        kind: &ResourceType,
        named: &[&str],
    ) -> Result<RequestRelationships, ApiError> {
        self.check_type(kind)?;
        let sent = match self.data.remove("relationships") {
            Some(Value::Object(sent)) => Some(sent),
            Some(_) => return Err(ApiError::invalid_request("not an object").at(RELATIONSHIPS)),
            None => None,
        };
        if let Some(name) = sent
            .iter()
            .flat_map(Map::keys)
            .find(|name| !named.contains(&name.as_str()))
        {
            return Err(refused(kind, name));
        }
        Ok(RequestRelationships { sent })
    }

    fn attributes<A: DeserializeOwned>(mut self, kind: &ResourceType) -> Result<A, ApiError> {
        self.relationships(kind, &[])?;
        // What is missing is pointed at by what should contain it.
        let (sent, base) = match self.data.remove("attributes") {
            Some(Value::Object(sent)) => (sent, "/data/attributes"),
            Some(_) => {
                return Err(ApiError::invalid_request("not an object").at("/data/attributes"));
            }
            None => (Map::new(), "/data"),
        };
        if let Some(name) = sent
            .keys()
            .find(|name| kind.read_only.contains(&name.as_str()))
        {
            return Err(read_only().at(format!("{base}/{}", escape(name))));
        }
        serde_path_to_error::deserialize(Value::Object(sent)).map_err(|e| {
            let at = format!("{base}{}", pointer(e.path()));
            ApiError::invalid_request(e).at(at)
        })
    }
}

/// For an optional attribute of a `PATCH` that cannot be emptied: absent is
/// `None`, and `null` is refused instead of being taken for absent.
pub fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// For an attribute of a `PATCH` that can be emptied: absent is `None`,
/// `null` is `Some(None)`.
pub fn nullable<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::deserialize(deserializer).map(Some)
}

const RELATIONSHIPS: &str = "/data/relationships";

/// The relationships a client sent: who the resource refers to.
#[derive(Debug)]
pub struct RequestRelationships {
    sent: Option<Map<String, Value>>,
}

impl RequestRelationships {
    /// One that the resource cannot be without.
    pub fn one<Id>(&self, name: &str, kind: &ResourceType) -> Result<Id, ApiError>
    where
        Id: FromStr<Err: Display>,
    {
        let Some(id) = self.optional(name, kind)? else {
            let at = if self.sent.is_some() {
                RELATIONSHIPS
            } else {
                "/data"
            };
            return Err(ApiError::invalid_request("missing relationship").at(at));
        };
        id.ok_or_else(|| {
            ApiError::invalid_request("not nullable").at(format!("{RELATIONSHIPS}/{name}/data"))
        })
    }

    /// One that can be absent: `None` if the client did not mention it (a
    /// `PATCH` leaves it as it is), `Some(None)` if it sent `null`.
    pub fn optional<Id>(
        &self,
        name: &str,
        kind: &ResourceType,
    ) -> Result<Option<Option<Id>>, ApiError>
    where
        Id: FromStr<Err: Display>,
    {
        let Some(sent) = self.sent.as_ref().and_then(|sent| sent.get(name)) else {
            return Ok(None);
        };
        let at = format!("{RELATIONSHIPS}/{name}");
        let wrong = |reason: &str, at: String| ApiError::invalid_request(reason).at(at);
        let identifier = match sent.get("data") {
            Some(Value::Null) => return Ok(Some(None)),
            Some(Value::Object(identifier)) => identifier,
            Some(_) => return Err(wrong("not a resource identifier", format!("{at}/data"))),
            None => return Err(wrong("no `data`", at)),
        };
        match (identifier.get("type"), identifier.get("id")) {
            (Some(sent), _) if sent != kind.name => {
                Err(wrong("another type", format!("{at}/data/type")))
            }
            (Some(_), Some(Value::String(id))) => id
                .parse()
                .map(|id| Some(Some(id)))
                .map_err(|e| ApiError::invalid_request(e).at(format!("{at}/data/id"))),
            _ => Err(wrong("not a resource identifier", format!("{at}/data"))),
        }
    }
}

/// Extractor for the arguments of an action (`POST /activities/{id}/cancel`).
/// An action is not a resource, so they are the document's `meta`:
/// `{"meta": {"reason": "..."}}`. One without arguments takes no body.
#[derive(Debug)]
pub struct ActionDocument {
    meta: Value,
}

impl<S: Send + Sync> FromRequest<S> for ActionDocument {
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self, ApiError> {
        match read(request, state).await? {
            Value::Object(mut document) => match document.remove("meta") {
                Some(meta @ Value::Object(_)) => Ok(Self { meta }),
                Some(_) => Err(ApiError::invalid_request("not an object").at("/meta")),
                None => Err(ApiError::invalid_request("no `meta`").at("")),
            },
            _ => Err(ApiError::invalid_request("not a document").at("")),
        }
    }
}

impl ActionDocument {
    pub fn arguments<A: DeserializeOwned>(self) -> Result<A, ApiError> {
        serde_path_to_error::deserialize(self.meta).map_err(|e| {
            let at = format!("/meta{}", pointer(e.path()));
            ApiError::invalid_request(e).at(at)
        })
    }
}

fn refused(kind: &ResourceType, name: &str) -> ApiError {
    let error = if kind.read_only.contains(&name) {
        read_only()
    } else {
        ApiError::invalid_request("no such relationship")
    };
    error.at(format!("{RELATIONSHIPS}/{}", escape(name)))
}

fn mismatch() -> ApiError {
    ApiError::plain(
        StatusCode::CONFLICT,
        "resource-mismatch",
        "the type or id of the body is not the one of this address",
    )
}

fn read_only() -> ApiError {
    ApiError::plain(
        StatusCode::FORBIDDEN,
        "read-only-member",
        "this member is set by the server",
    )
}

/// Where serde stopped, as the rest of a JSON pointer.
fn pointer(path: &Path) -> String {
    path.iter()
        .map(|segment| match segment {
            Segment::Seq { index } => format!("/{index}"),
            Segment::Map { key } => format!("/{}", escape(key)),
            Segment::Enum { .. } | Segment::Unknown => String::new(),
        })
        .collect()
}

fn escape(name: &str) -> String {
    name.replace('~', "~0").replace('/', "~1")
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use http_body_util::BodyExt as _;
    use serde_json::json;

    use super::*;
    use crate::auth::UserId;

    const PEOPLE: ResourceType = ResourceType {
        name: "people",
        read_only: &["createdAt", "owner"],
    };

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct New {
        name: String,
        #[serde(default)]
        tags: Vec<String>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Change {
        #[serde(default, deserialize_with = "present")]
        name: Option<String>,
    }

    async fn read(body: Value) -> Result<RequestDocument, ApiError> {
        let request = Request::post("/people")
            .header(CONTENT_TYPE, "application/vnd.api+json")
            .body(Body::from(body.to_string()))
            .unwrap();
        RequestDocument::from_request(request, &()).await
    }

    /// `(status, code, pointer)` of a refusal.
    async fn refusal(error: ApiError) -> (u16, String, Value) {
        let status = error.status().as_u16();
        let body = error.into_response().into_body().collect().await.unwrap();
        let body: Value = serde_json::from_slice(&body.to_bytes()).unwrap();
        let error = &body["errors"][0];
        assert_eq!(error["status"], status.to_string());
        (
            status,
            error["code"].as_str().unwrap().to_owned(),
            error["source"]["pointer"].clone(),
        )
    }

    #[tokio::test]
    async fn a_new_resource_gives_its_id_and_attributes() {
        let id = UserId::generate();
        let body = json!({ "data": {
            "type": "people", "id": id, "attributes": { "name": "Ana" },
        } });
        let (read_id, new): (UserId, New) = read(body).await.unwrap().create(&PEOPLE).unwrap();
        assert_eq!((read_id, new.name.as_str()), (id, "Ana"));
        assert_eq!(new.tags, Vec::<String>::new());
    }

    #[tokio::test]
    async fn a_refused_creation_points_at_the_reason() {
        let id = UserId::generate();
        let data = |change: &dyn Fn(&mut Value)| {
            let mut data = json!({
                "type": "people", "id": id, "attributes": { "name": "Ana" },
            });
            change(&mut data);
            json!({ "data": data })
        };
        let remove = |name: &'static str| {
            data(&move |d| {
                d.as_object_mut().unwrap().remove(name);
            })
        };
        for (body, status, code, pointer) in [
            (json!([]), 400, "invalid-request", ""),
            (json!({}), 400, "invalid-request", ""),
            (json!({ "data": [] }), 400, "invalid-request", "/data"),
            (remove("type"), 400, "invalid-request", "/data"),
            (remove("id"), 400, "invalid-request", "/data"),
            (remove("attributes"), 400, "invalid-request", "/data"),
            (
                data(&|d| d["type"] = json!("notes")),
                409,
                "resource-mismatch",
                "/data/type",
            ),
            (
                data(&|d| d["type"] = json!(1)),
                400,
                "invalid-request",
                "/data/type",
            ),
            (
                data(&|d| d["id"] = json!("nope")),
                400,
                "invalid-request",
                "/data/id",
            ),
            (
                data(&|d| d["attributes"] = json!({})),
                400,
                "invalid-request",
                "/data/attributes",
            ),
            (
                data(&|d| d["attributes"] = json!("Ana")),
                400,
                "invalid-request",
                "/data/attributes",
            ),
            (
                data(&|d| d["attributes"]["name"] = json!(1)),
                400,
                "invalid-request",
                "/data/attributes/name",
            ),
            (
                data(&|d| d["attributes"]["tags"] = json!(["a", 1])),
                400,
                "invalid-request",
                "/data/attributes/tags/1",
            ),
            (
                data(&|d| d["attributes"]["na/me"] = json!("typo")),
                400,
                "invalid-request",
                "/data/attributes/na~1me",
            ),
            (
                data(&|d| d["attributes"]["createdAt"] = json!("now")),
                403,
                "read-only-member",
                "/data/attributes/createdAt",
            ),
            (
                data(&|d| d["relationships"] = json!({ "owner": { "data": null } })),
                403,
                "read-only-member",
                "/data/relationships/owner",
            ),
            (
                data(&|d| d["relationships"] = json!({ "boss": { "data": null } })),
                400,
                "invalid-request",
                "/data/relationships/boss",
            ),
        ] {
            let sent = body.to_string();
            let result = match read(body).await {
                Ok(document) => document.create::<UserId, New>(&PEOPLE),
                Err(e) => Err(e),
            };
            assert_eq!(
                refusal(result.unwrap_err()).await,
                (status, code.to_owned(), json!(pointer)),
                "{sent}"
            );
        }
    }

    #[tokio::test]
    async fn a_change_takes_what_is_sent_for_the_resource_of_the_address() {
        let change = async |id: &str, attributes: Value| {
            let body = json!({ "data": {
                "type": "people", "id": id, "attributes": attributes,
            } });
            read(body).await.unwrap().update::<Change>(&PEOPLE, "a")
        };
        assert_eq!(
            change("a", json!({ "name": "Bea" })).await.unwrap().name,
            Some("Bea".to_owned())
        );
        assert_eq!(change("a", json!({})).await.unwrap().name, None);
        assert_eq!(
            refusal(change("a", json!({ "name": null })).await.unwrap_err()).await,
            (
                400,
                "invalid-request".to_owned(),
                json!("/data/attributes/name")
            )
        );
        assert_eq!(
            refusal(change("b", json!({})).await.unwrap_err()).await,
            (409, "resource-mismatch".to_owned(), json!("/data/id"))
        );
    }

    #[tokio::test]
    async fn a_relationship_is_absent_emptied_or_one_resource() {
        let sent = async |relationships: Value| {
            let body = json!({ "data": {
                "type": "people", "id": "a", "relationships": relationships,
            } });
            let mut document = read(body).await.unwrap();
            let sent = document.relationships(&PEOPLE, &["boss"])?;
            sent.optional::<UserId>("boss", &PEOPLE)
        };
        let id = UserId::generate();
        let boss = |data: Value| json!({ "boss": { "data": data } });
        let found = sent(boss(json!({ "type": "people", "id": id }))).await;
        assert_eq!(found.unwrap(), Some(Some(id)));
        assert_eq!(sent(boss(json!(null))).await.unwrap(), Some(None));
        assert_eq!(sent(json!({})).await.unwrap(), None);
        for (wrong, at) in [
            (json!([]), "/data/relationships"),
            (json!({ "boss": {} }), "/data/relationships/boss"),
            (boss(json!([])), "/data/relationships/boss/data"),
            (
                boss(json!({ "type": "people" })),
                "/data/relationships/boss/data",
            ),
            (
                boss(json!({ "type": "pets", "id": id })),
                "/data/relationships/boss/data/type",
            ),
            (
                boss(json!({ "type": "people", "id": "x" })),
                "/data/relationships/boss/data/id",
            ),
            (
                json!({ "pet": { "data": null } }),
                "/data/relationships/pet",
            ),
        ] {
            assert_eq!(
                refusal(sent(wrong.clone()).await.unwrap_err()).await,
                (400, "invalid-request".to_owned(), json!(at)),
                "{wrong}"
            );
        }
    }

    #[tokio::test]
    async fn the_arguments_of_an_action_are_its_meta() {
        let act = async |body: Value| {
            let request = Request::post("/")
                .header("content-type", crate::jsonapi::MEDIA_TYPE)
                .body(axum::body::Body::from(body.to_string()))
                .unwrap();
            ActionDocument::from_request(request, &())
                .await?
                .arguments::<New>()
        };
        let sent = act(json!({ "meta": { "name": "Ana" } })).await;
        assert_eq!(sent.unwrap().name, "Ana");
        for (wrong, at) in [
            (json!({ "data": null }), ""),
            (json!({ "meta": "Ana" }), "/meta"),
            (json!({ "meta": {} }), "/meta"),
            (json!({ "meta": { "name": 1 } }), "/meta/name"),
        ] {
            assert_eq!(
                refusal(act(wrong).await.unwrap_err()).await,
                (400, "invalid-request".to_owned(), json!(at))
            );
        }
    }
}

use rangkern_core::adapter::{Catalog, MAX_MANIFEST_BYTES, Manifest, ManifestError};
use serde_json::{Value, json};

const MANIFEST: &[u8] = include_bytes!("../../../examples/adapters/echo/adapter.json");
const SCHEMA: &[u8] = include_bytes!("../../../schemas/adapter-manifest-v1.schema.json");

fn fixture() -> Value {
    serde_json::from_slice(MANIFEST).unwrap()
}

fn parse(value: &Value) -> Result<Manifest, ManifestError> {
    Manifest::parse(&serde_json::to_vec(value).unwrap())
}

#[test]
fn validated_metadata_maps_capabilities_without_replacing_namespaces() {
    let manifest = Manifest::parse(MANIFEST).unwrap();
    assert_eq!(manifest.adapter_id(), "example");
    assert_eq!(manifest.compatibility().protocol_version, Some(1));
    let mut catalog = Catalog::default();
    catalog.insert(manifest).unwrap();
    assert_eq!(
        catalog.capability("example.echo").unwrap().id(),
        "example.echo"
    );
    assert_eq!(
        catalog.capability("example.info").unwrap().id(),
        "example.info"
    );
    assert!(catalog.capability("example.missing").is_none());
    assert!(catalog.capability("system.echo").is_none());
    assert_eq!(
        catalog.insert(Manifest::parse(MANIFEST).unwrap()),
        Err(ManifestError::NamespaceCollision)
    );
}

#[test]
fn rejects_malformed_duplicate_and_unknown_fields() {
    assert_eq!(
        Manifest::parse(b"{").unwrap_err(),
        ManifestError::InvalidJson
    );
    assert_eq!(
        Manifest::parse(b"{\"adapter_id\":\"\xff\"}").unwrap_err(),
        ManifestError::InvalidJson
    );
    let manifest = std::str::from_utf8(MANIFEST).unwrap();
    for (from, to) in [
        (
            "\"adapter_id\": \"example\"",
            "\"adapter_id\": \"example\", \"adapter_id\": \"other\"",
        ),
        (
            "\"timeout_ms\": 3000",
            "\"timeout_ms\": 1, \"timeout_ms\": 3000",
        ),
        (
            "\"required\": true",
            "\"required\": false, \"required\": true",
        ),
    ] {
        let modified = manifest.replace(from, to);
        assert_ne!(modified, manifest);
        assert_eq!(
            Manifest::parse(modified.as_bytes()).unwrap_err(),
            ManifestError::InvalidShape
        );
    }
    let mut value = fixture();
    value["executable"] = json!("/fixture-must-never-be-selected");
    assert_eq!(parse(&value).unwrap_err(), ManifestError::InvalidShape);
    value = fixture();
    value
        .as_object_mut()
        .unwrap()
        .remove("required_permissions");
    assert_eq!(parse(&value).unwrap_err(), ManifestError::InvalidShape);
    value = fixture();
    value["execution"] = json!(["one_request_per_process", "none"]);
    assert_eq!(parse(&value).unwrap_err(), ManifestError::InvalidShape);
    value = fixture();
    value["resource_limits"] = json!([3000, 262144, 4096, 1024]);
    assert_eq!(parse(&value).unwrap_err(), ManifestError::InvalidShape);
    value = fixture();
    value["capabilities"][0]["arguments"][0] = json!(["text", "string", true, 65536]);
    assert_eq!(parse(&value).unwrap_err(), ManifestError::InvalidShape);
}

#[test]
fn versions_and_transport_have_separate_validation() {
    let mut value = fixture();
    value["schema_version"] = json!(2);
    assert_eq!(
        parse(&value).unwrap_err(),
        ManifestError::UnsupportedSchemaVersion
    );
    value = fixture();
    value["transport"] = json!("shell");
    assert_eq!(
        parse(&value).unwrap_err(),
        ManifestError::UnsupportedTransport
    );
    value = fixture();
    value["protocol_versions"] = json!([2]);
    let compatibility = parse(&value).unwrap().compatibility();
    assert!(!compatibility.compatible);
    assert_eq!(compatibility.protocol_version, None);
}

#[test]
fn enforces_namespaces_and_unique_capabilities() {
    let mut value = fixture();
    for (id, error) in [
        ("system", ManifestError::ReservedNamespace),
        ("Bad.Example", ManifestError::InvalidIdentifier),
    ] {
        value["adapter_id"] = json!(id);
        assert_eq!(parse(&value).unwrap_err(), error);
    }
    value = fixture();
    value["capabilities"][1]["id"] = json!("system.info");
    assert_eq!(parse(&value).unwrap_err(), ManifestError::ReservedNamespace);
    value["capabilities"][1]["id"] = json!("other.info");
    assert_eq!(parse(&value).unwrap_err(), ManifestError::InvalidIdentifier);
    value["capabilities"][1]["id"] = json!("example.echo");
    assert_eq!(
        parse(&value).unwrap_err(),
        ManifestError::DuplicateCapability
    );
}

#[test]
fn enforces_argument_and_resource_contracts() {
    let mut value = fixture();
    value["capabilities"][0]["arguments"][0]["type"] = json!("object");
    assert_eq!(parse(&value).unwrap_err(), ManifestError::InvalidShape);
    value["capabilities"][0]["arguments"][0]["type"] = json!("integer");
    assert_eq!(parse(&value).unwrap_err(), ManifestError::InvalidArgument);
    value = fixture();
    value["capabilities"][0]["arguments"][0]["max_bytes"] = json!(0);
    assert_eq!(parse(&value).unwrap_err(), ManifestError::InvalidArgument);
    value = fixture();
    value["capabilities"][0]["arguments"][0]["max_bytes"] = Value::Null;
    assert_eq!(parse(&value).unwrap_err(), ManifestError::InvalidShape);
    value = fixture();
    value["resource_limits"]["timeout_ms"] = json!(30_001);
    assert_eq!(parse(&value).unwrap_err(), ManifestError::InvalidLimits);
    value = fixture();
    value["resource_limits"]["stdin_bytes"] = json!(262_145);
    assert_eq!(parse(&value).unwrap_err(), ManifestError::InvalidLimits);
}

#[test]
fn caps_manifest_bytes_and_container_depth() {
    let mut padded = MANIFEST.to_vec();
    padded.resize(MAX_MANIFEST_BYTES, b' ');
    assert!(Manifest::parse(&padded).is_ok());
    padded.push(b' ');
    assert_eq!(
        Manifest::parse(&padded).unwrap_err(),
        ManifestError::TooLarge
    );
    let padded = format!("{}0{}", "[".repeat(9), "]".repeat(9));
    assert_eq!(
        Manifest::parse(padded.as_bytes()).unwrap_err(),
        ManifestError::TooDeep
    );
    let mut manifest = fixture();
    manifest["description"] = json!(r#""[[[[[[[[[[[\]]]]]]]]]]]]]"#);
    assert!(parse(&manifest).is_ok());
}

#[test]
fn schema_and_runtime_agree_on_resource_bounds() {
    let schema: Value = serde_json::from_slice(SCHEMA).unwrap();
    let limits = &schema["properties"]["resource_limits"]["properties"];
    for field in ["timeout_ms", "stdin_bytes", "stdout_bytes", "stderr_bytes"] {
        let mut value = fixture();
        let max = limits[field]["maximum"].as_u64().unwrap();
        let min = limits[field]["minimum"].as_u64().unwrap();
        value["resource_limits"][field] = json!(min);
        assert!(parse(&value).is_ok(), "{field}");
        value["resource_limits"][field] = json!(max);
        assert!(parse(&value).is_ok(), "{field}");
        value["resource_limits"][field] = json!(max + 1);
        assert_eq!(parse(&value).unwrap_err(), ManifestError::InvalidLimits);
    }
}

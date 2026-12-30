//! `AppxManifest.xml` property extraction for `StoreAppHelper`.
//!
//! Mirrors the C# `XmlDocument` + `XmlNamespaceManager` lookups:
//! `//ns:Properties` where `ns` is the root element's namespace, then the
//! first `ns:DisplayName/text()`, `ns:Logo/text()` and
//! `ns:PublisherDisplayName/text()` child text nodes.

use quick_xml::events::Event;
use quick_xml::Reader;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ManifestProperties {
    pub display_name: Option<String>,
    pub logo: Option<String>,
    pub publisher_display_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestError {
    /// The XML could not be parsed (`XmlException` in C#).
    Malformed,
    /// Document has no root element (C# `DocumentElement!` NRE).
    NoRoot,
    /// No `ns:Properties` node matched (C# `properties!` NRE).
    NoProperties,
}

impl ManifestError {
    pub fn message(&self) -> &'static str {
        match self {
            ManifestError::Malformed => "Manifest XML is malformed",
            ManifestError::NoRoot => "Manifest XML has no root element",
            ManifestError::NoProperties => "Manifest XML has no Properties element",
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Scope {
    default_ns: Option<String>,
    prefixes: Vec<(String, String)>,
}

impl Scope {
    fn from_parent(parent: Option<&Scope>) -> Self {
        match parent {
            Some(p) => p.clone(),
            None => Scope::default(),
        }
    }

    fn set(&mut self, prefix: Option<&str>, uri: String) {
        match prefix {
            None => self.default_ns = Some(uri),
            Some(prefix) => {
                self.prefixes.retain(|(p, _)| p != prefix);
                self.prefixes.push((prefix.to_string(), uri));
            }
        }
    }

    fn resolve(&self, qname: &str) -> String {
        match qname.split_once(':') {
            Some((prefix, _)) => self
                .prefixes
                .iter()
                .rev()
                .find(|(p, _)| p == prefix)
                .map(|(_, uri)| uri.clone())
                .unwrap_or_default(),
            None => self.default_ns.clone().unwrap_or_default(),
        }
    }
}

fn local_name(qname: &str) -> &str {
    match qname.rsplit_once(':') {
        Some((_, local)) => local,
        None => qname,
    }
}

fn apply_declarations(scope: &mut Scope, e: &quick_xml::events::BytesStart<'_>) {
    for attr in e.attributes().flatten() {
        let key = attr.key.as_ref();
        let value = attr.value.to_string();
        if key == "xmlns" {
            scope.set(None, value);
        } else if let Some(prefix) = key.strip_prefix("xmlns:") {
            scope.set(Some(prefix), value);
        }
    }
}

fn push_reference(buf: &mut String, e: &quick_xml::events::BytesRef<'_>) -> Result<(), ManifestError> {
    match e.resolve_char_ref() {
        Ok(Some(ch)) => {
            buf.push(ch);
            Ok(())
        }
        Ok(None) => match quick_xml::escape::resolve_predefined_entity(e) {
            Some(entity) => {
                buf.push_str(entity);
                Ok(())
            }
            None => Err(ManifestError::Malformed),
        },
        Err(_) => Err(ManifestError::Malformed),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    DisplayName,
    Logo,
    PublisherDisplayName,
}

struct Collecting {
    field: Field,
    depth: usize,
    seen_text: bool,
    buffer: String,
}

/// Parse an app manifest and pull out the three text properties.
pub fn parse_manifest(xml: &str) -> Result<ManifestProperties, ManifestError> {
    let mut reader = Reader::from_str(xml);
    let mut scopes: Vec<Scope> = Vec::new();
    let mut depth: usize = 0;
    let mut root_ns: Option<String> = None;
    let mut in_properties_depth: Option<usize> = None;
    let mut found_properties = false;
    let mut chosen = [false; 3];
    let mut collecting: Option<Collecting> = None;
    let mut props = ManifestProperties::default();

    fn field_index(field: Field) -> usize {
        match field {
            Field::DisplayName => 0,
            Field::Logo => 1,
            Field::PublisherDisplayName => 2,
        }
    }

    fn field_from_local(local: &str) -> Option<Field> {
        match local {
            "DisplayName" => Some(Field::DisplayName),
            "Logo" => Some(Field::Logo),
            "PublisherDisplayName" => Some(Field::PublisherDisplayName),
            _ => None,
        }
    }

    fn store(props: &mut ManifestProperties, field: Field, value: Option<String>) {
        match field {
            Field::DisplayName => props.display_name = value,
            Field::Logo => props.logo = value,
            Field::PublisherDisplayName => props.publisher_display_name = value,
        }
    }

    loop {
        let event = reader.read_event().map_err(|_| ManifestError::Malformed)?;
        match event {
            Event::Start(e) => {
                let qname = e.name().as_ref().to_string();
                let mut scope = Scope::from_parent(scopes.last());
                apply_declarations(&mut scope, &e);
                let ns = scope.resolve(&qname);
                let local = local_name(&qname).to_string();
                scopes.push(scope);
                depth += 1;

                if depth == 1 {
                    root_ns = Some(ns.clone());
                }

                let root_matches = root_ns.as_deref() == Some(ns.as_str());

                if in_properties_depth == Some(depth - 1) {
                    if root_matches
                        && let Some(field) = field_from_local(&local)
                        && !chosen[field_index(field)]
                    {
                        chosen[field_index(field)] = true;
                        collecting = Some(Collecting {
                            field,
                            depth,
                            seen_text: false,
                            buffer: String::new(),
                        });
                    }
                } else if root_matches
                    && local == "Properties"
                    && in_properties_depth.is_none()
                    && depth > 1
                {
                    in_properties_depth = Some(depth);
                    found_properties = true;
                }
            }
            Event::Empty(e) => {
                let qname = e.name().as_ref().to_string();
                let mut scope = Scope::from_parent(scopes.last());
                apply_declarations(&mut scope, &e);
                let ns = scope.resolve(&qname);
                let local = local_name(&qname).to_string();
                let element_depth = depth + 1;

                if depth == 0 {
                    root_ns = Some(ns.clone());
                }

                let root_matches = root_ns.as_deref() == Some(ns.as_str());

                if in_properties_depth == Some(depth) {
                    if root_matches
                        && let Some(field) = field_from_local(&local)
                        && !chosen[field_index(field)]
                    {
                        // Self-closing child: the element exists but has no text node.
                        chosen[field_index(field)] = true;
                    }
                } else if root_matches
                    && local == "Properties"
                    && in_properties_depth.is_none()
                    && element_depth > 1
                {
                    found_properties = true;
                }
            }
            Event::Text(e) => {
                if let Some(collecting) = collecting.as_mut() {
                    collecting.seen_text = true;
                    collecting.buffer.push_str(e.as_ref());
                }
            }
            Event::GeneralRef(e) => {
                if let Some(collecting) = collecting.as_mut() {
                    collecting.seen_text = true;
                    push_reference(&mut collecting.buffer, &e)?;
                }
            }
            Event::CData(e) => {
                if let Some(collecting) = collecting.as_mut() {
                    collecting.seen_text = true;
                    collecting.buffer.push_str(e.as_ref());
                }
            }
            Event::End(_) => {
                if let Some(active) = collecting.as_ref()
                    && active.depth == depth
                {
                    let active = collecting.take().expect("checked above");
                    let value = if active.seen_text {
                        Some(active.buffer)
                    } else {
                        None
                    };
                    store(&mut props, active.field, value);
                }
                if in_properties_depth == Some(depth) {
                    in_properties_depth = None;
                }
                scopes.pop();
                depth = depth.saturating_sub(1);
            }
            Event::Eof => break,
            _ => {}
        }
    }

    // quick-xml stops cleanly at EOF without flagging unclosed elements; an
    // XmlDocument would throw XmlException("Unexpected end of file"), and every
    // real manifest closes its root.
    if depth != 0 {
        return Err(ManifestError::Malformed);
    }
    if root_ns.is_none() {
        return Err(ManifestError::NoRoot);
    }
    if !found_properties {
        return Err(ManifestError::NoProperties);
    }
    Ok(props)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
         xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10">
  <Identity Name="Test.Pkg" Publisher="CN=Test" Version="1.0.0.0" />
  <Properties>
    <DisplayName>ms-resource:AppName</DisplayName>
    <PublisherDisplayName>Test &amp; Co</PublisherDisplayName>
    <Logo>Assets\Logo.png</Logo>
  </Properties>
  <Applications>
    <Application Id="App">
      <uap:VisualElements DisplayName="Ignored" />
    </Application>
  </Applications>
</Package>"#;

    #[test]
    fn extracts_properties_in_root_namespace() {
        let props = parse_manifest(MANIFEST).expect("parse");
        assert_eq!(props.display_name.as_deref(), Some("ms-resource:AppName"));
        assert_eq!(props.publisher_display_name.as_deref(), Some("Test & Co"));
        assert_eq!(props.logo.as_deref(), Some(r"Assets\Logo.png"));
    }

    #[test]
    fn missing_properties_is_an_error() {
        let xml = r#"<Package xmlns="urn:x"><Identity /></Package>"#;
        assert_eq!(parse_manifest(xml), Err(ManifestError::NoProperties));
    }

    #[test]
    fn malformed_xml_is_an_error() {
        assert_eq!(parse_manifest("<Package><Properties>"), Err(ManifestError::Malformed));
    }

    #[test]
    fn self_closing_logo_has_no_text_node() {
        let xml = r#"<Package xmlns="urn:x"><Properties><Logo /></Properties></Package>"#;
        let props = parse_manifest(xml).expect("parse");
        assert_eq!(props.logo, None);
    }

    #[test]
    fn first_matching_child_wins() {
        let xml = r#"<Package xmlns="urn:x"><Properties><DisplayName>One</DisplayName><DisplayName>Two</DisplayName></Properties></Package>"#;
        let props = parse_manifest(xml).expect("parse");
        assert_eq!(props.display_name.as_deref(), Some("One"));
    }
}

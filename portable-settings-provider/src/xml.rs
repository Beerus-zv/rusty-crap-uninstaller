//! Minimal XmlDocument-compatible tree, parser and serializer.
//!
//! The provider only needs a slice of System.Xml: load a file, select nodes by a
//! slash path, set InnerText, create elements and save back with the exact bytes
//! `XmlDocument.Save` produces. The serializer mirrors the observed .NET 8
//! XmlTextWriter output (UTF-8 BOM when a declaration is present, CRLF line ends,
//! two-space indent, `<X />` vs `<X>\r\n</X>` rules).

use std::fmt;
use std::path::Path;

pub const CRLF: &str = "\r\n";
const INDENT: &str = "  ";

const DECL_ALREADY: &str = "This document already has a 'XmlDeclaration' node.";
const ROOT_ALREADY: &str = "This document already has a 'DocumentElement' node.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum XmlError {
    /// System.Xml.XmlException
    Xml(String),
    /// System.ArgumentException
    Argument {
        message: String,
        param: Option<&'static str>,
    },
    /// System.InvalidOperationException
    InvalidOperation(String),
    /// System.IO.*
    Io(String),
}

impl XmlError {
    pub fn argument(message: impl Into<String>, param: Option<&'static str>) -> Self {
        XmlError::Argument {
            message: message.into(),
            param,
        }
    }
}

impl fmt::Display for XmlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // .NET's Exception.ToString() prefixes the exception type name; the
            // provider prints exceptions with ToString(), so keep that shape.
            XmlError::Xml(m) => write!(f, "System.Xml.XmlException: {m}"),
            XmlError::Argument { message, param } => match param {
                Some(p) => write!(f, "System.ArgumentException: {message} (Parameter '{p}')"),
                None => write!(f, "System.ArgumentException: {message}"),
            },
            XmlError::InvalidOperation(m) => {
                write!(f, "System.InvalidOperationException: {m}")
            }
            XmlError::Io(m) => write!(f, "System.IO.IOException: {m}"),
        }
    }
}

impl std::error::Error for XmlError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlDeclaration {
    pub version: String,
    pub encoding: Option<String>,
    pub standalone: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum XmlNode {
    Element(Element),
    Text(String),
    CData(String),
    Comment(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    pub name: String,
    pub attributes: Vec<(String, String)>,
    pub children: Vec<XmlNode>,
    /// True when the element was created fresh or parsed from `<X />`; an
    /// element with no children renders as `<X />` only in that case. Elements
    /// parsed from `<X></X>` keep the explicit end-tag form.
    pub empty_tag: bool,
}

impl Element {
    pub fn new(name: impl Into<String>) -> Self {
        Element {
            name: name.into(),
            attributes: Vec::new(),
            children: Vec::new(),
            empty_tag: true,
        }
    }

    pub fn child(&self, name: &str) -> Option<&Element> {
        self.children.iter().find_map(|n| match n {
            XmlNode::Element(e) if e.name == name => Some(e),
            _ => None,
        })
    }

    pub fn child_mut(&mut self, name: &str) -> Option<&mut Element> {
        self.children.iter_mut().find_map(|n| match n {
            XmlNode::Element(e) if e.name == name => Some(e),
            _ => None,
        })
    }

    pub fn append_child(&mut self, child: Element) {
        self.children.push(XmlNode::Element(child));
    }

    pub fn has_child_nodes(&self) -> bool {
        !self.children.is_empty()
    }

    /// XmlNode.InnerText getter: concatenation of all descendant text and CDATA.
    pub fn inner_text(&self) -> String {
        let mut out = String::new();
        collect_inner_text(self, &mut out);
        out
    }

    /// XmlNode.InnerText setter: replaces all children with one text node.
    /// Even an empty string creates the text node, which changes serialization
    /// from `<X />` to `<X>\r\n</X>`.
    pub fn set_inner_text(&mut self, value: &str) {
        self.children.clear();
        self.children.push(XmlNode::Text(value.to_string()));
        self.empty_tag = false;
    }

    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

fn collect_inner_text(el: &Element, out: &mut String) {
    for node in &el.children {
        match node {
            XmlNode::Text(t) => out.push_str(t),
            XmlNode::CData(c) => out.push_str(c),
            XmlNode::Element(e) => collect_inner_text(e, out),
            XmlNode::Comment(_) => {}
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct XmlDocument {
    pub declaration: Option<XmlDeclaration>,
    pub prolog: Vec<XmlNode>,
    pub root: Option<Element>,
    pub epilog: Vec<XmlNode>,
}

impl XmlDocument {
    pub fn new() -> Self {
        XmlDocument::default()
    }

    pub fn create_xml_declaration(
        version: &str,
        encoding: Option<&str>,
        standalone: Option<&str>,
    ) -> XmlDeclaration {
        XmlDeclaration {
            version: version.to_string(),
            encoding: encoding.map(str::to_string),
            standalone: standalone.map(str::to_string),
        }
    }

    pub fn create_element(name: &str) -> Result<Element, XmlError> {
        validate_element_name(name)?;
        Ok(Element::new(name))
    }

    pub fn append_declaration(&mut self, decl: XmlDeclaration) -> Result<(), XmlError> {
        if self.declaration.is_some() {
            return Err(XmlError::InvalidOperation(DECL_ALREADY.to_string()));
        }
        self.declaration = Some(decl);
        Ok(())
    }

    pub fn append_root(&mut self, el: Element) -> Result<(), XmlError> {
        if self.root.is_some() {
            return Err(XmlError::InvalidOperation(ROOT_ALREADY.to_string()));
        }
        self.root = Some(el);
        Ok(())
    }

    pub fn document_element(&self) -> Option<&Element> {
        self.root.as_ref()
    }

    pub fn document_element_mut(&mut self) -> Option<&mut Element> {
        self.root.as_mut()
    }

    /// XmlDocument.SelectSingleNode for the simple slash paths the provider
    /// builds (`Settings`, `Settings/name`, `Settings/machine/name`).
    /// Malformed XPath surfaces as an error, matching the exceptions the
    /// original catches around its selects.
    pub fn select_single_node(&self, xpath: &str) -> Result<Option<&Element>, XmlError> {
        if xpath.is_empty() {
            return Err(XmlError::Xml("Expression must not be empty.".to_string()));
        }
        let mut current = match self.root.as_ref() {
            Some(r) => r,
            None => return Ok(None),
        };
        for (i, segment) in xpath.split('/').enumerate() {
            if segment.is_empty() || !is_xpath_name_segment(segment) {
                return Err(XmlError::Xml(format!(
                    "'{xpath}' has an invalid token at segment {i}."
                )));
            }
            if i == 0 {
                if current.name == segment {
                    continue;
                }
                return Ok(None);
            }
            match current.child(segment) {
                Some(next) => current = next,
                None => return Ok(None),
            }
        }
        Ok(Some(current))
    }

    pub fn select_single_node_mut(
        &mut self,
        xpath: &str,
    ) -> Result<Option<&mut Element>, XmlError> {
        // Validate through the immutable path first so error behavior is shared.
        if self.select_single_node(xpath)?.is_none() {
            return Ok(None);
        }
        let mut current = match self.root.as_mut() {
            Some(r) => r,
            None => return Ok(None),
        };
        for (i, segment) in xpath.split('/').enumerate() {
            if i == 0 {
                continue;
            }
            current = match current.child_mut(segment) {
                Some(next) => next,
                None => return Ok(None),
            };
        }
        Ok(Some(current))
    }

    /// Reads and parses a file into this document. On parse failure the
    /// document keeps whatever top-level nodes were completed before the error
    /// (a declaration, for instance), mirroring how XmlDocument.Load mutates
    /// the instance before throwing and how the provider's catch block then
    /// trips over the leftover node.
    pub fn load_into(&mut self, path: &Path) -> Result<(), XmlError> {
        let bytes = std::fs::read(path).map_err(|e| XmlError::Io(e.to_string()))?;
        let text = decode_bytes(&bytes)?;
        self.reset();
        let mut parser = Parser {
            chars: text.chars().collect(),
            pos: 0,
        };
        parser.parse_document_into(self)
    }

    fn reset(&mut self) {
        self.declaration = None;
        self.prolog.clear();
        self.root = None;
        self.epilog.clear();
    }

    pub fn save(&self, path: &Path) -> Result<(), XmlError> {
        let bytes = self.to_bytes();
        std::fs::write(path, bytes).map_err(|e| XmlError::Io(e.to_string()))
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let has_decl = self.declaration.is_some();
        let mut text = String::new();
        let mut first = true;

        if let Some(decl) = &self.declaration {
            text.push_str("<?xml version=\"");
            text.push_str(&decl.version);
            text.push('"');
            if let Some(enc) = &decl.encoding {
                text.push_str(" encoding=\"");
                text.push_str(enc);
                text.push('"');
            }
            if let Some(st) = &decl.standalone {
                if !st.is_empty() {
                    text.push_str(" standalone=\"");
                    text.push_str(st);
                    text.push('"');
                }
            }
            text.push_str("?>");
            first = false;
        }

        for node in &self.prolog {
            if !first {
                text.push_str(CRLF);
            }
            first = false;
            write_top_node(node, &mut text);
        }
        if let Some(root) = &self.root {
            if !first {
                text.push_str(CRLF);
            }
            first = false;
            write_element(root, 0, &mut text);
        }
        for node in &self.epilog {
            if !first {
                text.push_str(CRLF);
            }
            first = false;
            write_top_node(node, &mut text);
        }

        let encoding = self
            .declaration
            .as_ref()
            .and_then(|d| d.encoding.as_deref())
            .unwrap_or("utf-8");
        let emit_bom = has_decl && encoding.eq_ignore_ascii_case("utf-8");
        let mut bytes = Vec::with_capacity(text.len() + 3);
        if emit_bom {
            bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        }
        bytes.extend_from_slice(text.as_bytes());
        bytes
    }
}

fn write_top_node(node: &XmlNode, out: &mut String) {
    match node {
        XmlNode::Element(e) => write_element(e, 0, out),
        XmlNode::Comment(c) => {
            out.push_str("<!--");
            out.push_str(c);
            out.push_str("-->");
        }
        XmlNode::Text(t) => out.push_str(&escape_text(t)),
        XmlNode::CData(c) => {
            out.push_str("<![CDATA[");
            out.push_str(c);
            out.push_str("]]>");
        }
    }
}

fn indent(level: usize, out: &mut String) {
    for _ in 0..level {
        out.push_str(INDENT);
    }
}

fn write_element(el: &Element, depth: usize, out: &mut String) {
    out.push('<');
    out.push_str(&el.name);
    for (k, v) in &el.attributes {
        out.push(' ');
        out.push_str(k);
        out.push_str("=\"");
        out.push_str(&escape_attr(v));
        out.push('"');
    }

    if el.children.is_empty() {
        if el.empty_tag {
            out.push_str(" />");
        } else {
            out.push('>');
            out.push_str(CRLF);
            indent(depth, out);
            out.push_str("</");
            out.push_str(&el.name);
            out.push('>');
        }
        return;
    }

    out.push('>');
    let has_block_children = el
        .children
        .iter()
        .any(|c| matches!(c, XmlNode::Element(_) | XmlNode::Comment(_)));

    if has_block_children {
        for child in &el.children {
            match child {
                XmlNode::Text(t) => out.push_str(&escape_text(t)),
                XmlNode::CData(c) => {
                    out.push_str("<![CDATA[");
                    out.push_str(c);
                    out.push_str("]]>");
                }
                XmlNode::Comment(c) => {
                    out.push_str(CRLF);
                    indent(depth + 1, out);
                    out.push_str("<!--");
                    out.push_str(c);
                    out.push_str("-->");
                }
                XmlNode::Element(e) => {
                    out.push_str(CRLF);
                    indent(depth + 1, out);
                    write_element(e, depth + 1, out);
                }
            }
        }
        out.push_str(CRLF);
        indent(depth, out);
        out.push_str("</");
        out.push_str(&el.name);
        out.push('>');
    } else {
        let mut body = String::new();
        for child in &el.children {
            match child {
                XmlNode::Text(t) => body.push_str(&escape_text(t)),
                XmlNode::CData(c) => {
                    body.push_str("<![CDATA[");
                    body.push_str(c);
                    body.push_str("]]>");
                }
                XmlNode::Element(_) | XmlNode::Comment(_) => {}
            }
        }
        if body.is_empty() {
            out.push_str(CRLF);
            indent(depth, out);
            out.push_str("</");
            out.push_str(&el.name);
            out.push('>');
        } else {
            out.push_str(&body);
            out.push_str("</");
            out.push_str(&el.name);
            out.push('>');
        }
    }
}

fn escape_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

fn escape_attr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("&#xA;"),
            '\r' => out.push_str("&#xD;"),
            '\t' => out.push_str("&#x9;"),
            _ => out.push(c),
        }
    }
    out
}

fn decode_bytes(bytes: &[u8]) -> Result<String, XmlError> {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8(bytes[3..].to_vec())
            .map_err(|e| XmlError::Xml(format!("Invalid UTF-8: {e}")));
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let (cow, _, _) = encoding_rs::UTF_16LE.decode(&bytes[2..]);
        return Ok(cow.into_owned());
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let (cow, _, _) = encoding_rs::UTF_16BE.decode(&bytes[2..]);
        return Ok(cow.into_owned());
    }
    String::from_utf8(bytes.to_vec()).map_err(|e| XmlError::Xml(format!("Invalid UTF-8: {e}")))
}

// ---------------------------------------------------------------------------
// Name validation and XmlConvert.EncodeName
// ---------------------------------------------------------------------------

/// .NET's XmlDocument.CreateElement accepts names beginning with a digit
/// (`1pc` is allowed) but rejects characters outside the XML NameChar set.
pub fn validate_element_name(name: &str) -> Result<(), XmlError> {
    if name.is_empty() {
        return Err(XmlError::argument(
            "The local name of elements or attributes cannot be null or an empty string.",
            None,
        ));
    }
    for (i, c) in name.chars().enumerate() {
        if i == 0 && c == ':' {
            return Err(XmlError::Xml(format!(
                "The character '{c}', hex value 0x{:X}, cannot be included in a name.",
                c as u32
            )));
        }
        if !is_name_char(c) {
            return Err(XmlError::Xml(format!(
                "The character '{c}', hex value 0x{:X}, cannot be included in a name.",
                c as u32
            )));
        }
    }
    Ok(())
}

fn is_name_char(c: char) -> bool {
    let cp = c as u32;
    matches!(cp,
        0x3A | 0x41..=0x5A | 0x5F | 0x61..=0x7A
        | 0x2D | 0x2E | 0x30..=0x39| 0xB7
        | 0xC0..=0xD6 | 0xD8..=0xF6 | 0xF8..=0x2FF
        | 0x300..=0x36F | 0x370..=0x37D | 0x37F..=0x1FFF
        | 0x200C..=0x200D | 0x203F..=0x2040 | 0x2070..=0x218F
        | 0x2C00..=0x2FEF | 0x3001..=0xD7FF | 0xF900..=0xFDCF
        | 0xFDF0..=0xFFFD | 0x10000..=0xEFFFF)
}

fn is_xpath_name_segment(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    s.chars().all(is_name_char)
}

// Ranges where XmlConvert.EncodeName keeps a character untouched, measured
// against .NET 8 on this machine. Kept as probe strings to stay compact.
const ENC_START_RANGES: &str = "3A-3A;41-5A;5F-5F;61-7A;C0-D6;D8-F6;F8-131;134-13E;141-148;14A-17E;180-1C3;1CD-1F0;1F4-1F5;1FA-217;250-2A8;2BB-2C1;386-386;388-38A;38C-38C;38E-3A1;3A3-3CE;3D0-3D6;3DA-3DA;3DC-3DC;3DE-3DE;3E0-3E0;3E2-3F3;401-40C;40E-44F;451-45C;45E-481;490-4C4;4C7-4C8;4CB-4CC;4D0-4EB;4EE-4F5;4F8-4F9;531-556;559-559;561-586;5D0-5EA;5F0-5F2;621-63A;641-64A;671-6B7;6BA-6BE;6C0-6CE;6D0-6D3;6D5-6D5;6E5-6E6;905-939;93D-93D;958-961;985-98C;98F-990;993-9A8;9AA-9B0;9B2-9B2;9B6-9B9;9DC-9DD;9DF-9E1;9F0-9F1;A05-A0A;A0F-A10;A13-A28;A2A-A30;A32-A33;A35-A36;A38-A39;A59-A5C;A5E-A5E;A72-A74;A85-A8B;A8D-A8D;A8F-A91;A93-AA8;AAA-AB0;AB2-AB3;AB5-AB9;ABD-ABD;AE0-AE0;B05-B0C;B0F-B10;B13-B28;B2A-B30;B32-B33;B36-B39;B3D-B3D;B5C-B5D;B5F-B61;B85-B8A;B8E-B90;B92-B95;B99-B9A;B9C-B9C;B9E-B9F;BA3-BA4;BA8-BAA;BAE-BB5;BB7-BB9;C05-C0C;C0E-C10;C12-C28;C2A-C33;C35-C39;C60-C61;C85-C8C;C8E-C90;C92-CA8;CAA-CB3;CB5-CB9;CDE-CDE;CE0-CE1;D05-D0C;D0E-D10;D12-D28;D2A-D39;D60-D61;E01-E2E;E30-E30;E32-E33;E40-E45;E81-E82;E84-E84;E87-E88;E8A-E8A;E8D-E8D;E94-E97;E99-E9F;EA1-EA3;EA5-EA5;EA7-EA7;EAA-EAB;EAD-EAE;EB0-EB0;EB2-EB3;EBD-EBD;EC0-EC4;F40-F47;F49-F69;10A0-10C5;10D0-10F6;1100-1100;1102-1103;1105-1107;1109-1109;110B-110C;110E-1112;113C-113C;113E-113E;1140-1140;114C-114C;114E-114E;1150-1150;1154-1155;1159-1159;115F-1161;1163-1163;1165-1165;1167-1167;1169-1169;116D-116E;1172-1173;1175-1175;119E-119E;11A8-11A8;11AB-11AB;11AE-11AF;11B7-11B8;11BA-11BA;11BC-11C2;11EB-11EB;11F0-11F0;11F9-11F9;1E00-1E9B;1EA0-1EF9;1F00-1F15;1F18-1F1D;1F20-1F45;1F48-1F4D;1F50-1F57;1F59-1F59;1F5B-1F5B;1F5D-1F5D;1F5F-1F7D;1F80-1FB4;1FB6-1FBC;1FBE-1FBE;1FC2-1FC4;1FC6-1FCC;1FD0-1FD3;1FD6-1FDB;1FE0-1FEC;1FF2-1FF4;1FF6-1FFC;2126-2126;212A-212B;212E-212E;2180-2182;3007-3007;3021-3029;3041-3094;30A1-30FA;3105-312C;4E00-9FA5;AC00-D7A3;";

const ENC_REST_RANGES: &str = "2D-2E;30-3A;41-5A;5F-5F;61-7A;B7-B7;C0-D6;D8-F6;F8-131;134-13E;141-148;14A-17E;180-1C3;1CD-1F0;1F4-1F5;1FA-217;250-2A8;2BB-2C1;2D0-2D1;300-345;360-361;386-38A;38C-38C;38E-3A1;3A3-3CE;3D0-3D6;3DA-3DA;3DC-3DC;3DE-3DE;3E0-3E0;3E2-3F3;401-40C;40E-44F;451-45C;45E-481;483-486;490-4C4;4C7-4C8;4CB-4CC;4D0-4EB;4EE-4F5;4F8-4F9;531-556;559-559;561-586;591-5A1;5A3-5B9;5BB-5BD;5BF-5BF;5C1-5C2;5C4-5C4;5D0-5EA;5F0-5F2;621-63A;640-652;660-669;670-6B7;6BA-6BE;6C0-6CE;6D0-6D3;6D5-6E8;6EA-6ED;6F0-6F9;901-903;905-939;93C-94D;951-954;958-963;966-96F;981-983;985-98C;98F-990;993-9A8;9AA-9B0;9B2-9B2;9B6-9B9;9BC-9BC;9BE-9C4;9C7-9C8;9CB-9CD;9D7-9D7;9DC-9DD;9DF-9E3;9E6-9F1;A02-A02;A05-A0A;A0F-A10;A13-A28;A2A-A30;A32-A33;A35-A36;A38-A39;A3C-A3C;A3E-A42;A47-A48;A4B-A4D;A59-A5C;A5E-A5E;A66-A74;A81-A83;A85-A8B;A8D-A8D;A8F-A91;A93-AA8;AAA-AB0;AB2-AB3;AB5-AB9;ABC-AC5;AC7-AC9;ACB-ACD;AE0-AE0;AE6-AEF;B01-B03;B05-B0C;B0F-B10;B13-B28;B2A-B30;B32-B33;B36-B39;B3C-B43;B47-B48;B4B-B4D;B56-B57;B5C-B5D;B5F-B61;B66-B6F;B82-B83;B85-B8A;B8E-B90;B92-B95;B99-B9A;B9C-B9C;B9E-B9F;BA3-BA4;BA8-BAA;BAE-BB5;BB7-BB9;BBE-BC2;BC6-BC8;BCA-BCD;BD7-BD7;BE7-BEF;C01-C03;C05-C0C;C0E-C10;C12-C28;C2A-C33;C35-C39;C3E-C44;C46-C48;C4A-C4D;C55-C56;C60-C61;C66-C6F;C82-C83;C85-C8C;C8E-C90;C92-CA8;CAA-CB3;CB5-CB9;CBE-CC4;CC6-CC8;CCA-CCD;CD5-CD6;CDE-CDE;CE0-CE1;CE6-CEF;D02-D03;D05-D0C;D0E-D10;D12-D28;D2A-D39;D3E-D43;D46-D48;D4A-D4D;D57-D57;D60-D61;D66-D6F;E01-E2E;E30-E3A;E40-E4E;E50-E59;E81-E82;E84-E84;E87-E88;E8A-E8A;E8D-E8D;E94-E97;E99-E9F;EA1-EA3;EA5-EA5;EA7-EA7;EAA-EAB;EAD-EAE;EB0-EB9;EBB-EBD;EC0-EC4;EC6-EC6;EC8-ECD;ED0-ED9;F18-F19;F20-F29;F35-F35;F37-F37;F39-F39;F3E-F47;F49-F69;F71-F84;F86-F8B;F90-F95;F97-F97;F99-FAD;FB1-FB7;FB9-FB9;10A0-10C5;10D0-10F6;1100-1100;1102-1103;1105-1107;1109-1109;110B-110C;110E-1112;113C-113C;113E-113E;1140-1140;114C-114C;114E-114E;1150-1150;1154-1155;1159-1159;115F-1161;1163-1163;1165-1165;1167-1167;1169-1169;116D-116E;1172-1173;1175-1175;119E-119E;11A8-11A8;11AB-11AB;11AE-11AF;11B7-11B8;11BA-11BA;11BC-11C2;11EB-11EB;11F0-11F0;11F9-11F9;1E00-1E9B;1EA0-1EF9;1F00-1F15;1F18-1F1D;1F20-1F45;1F48-1F4D;1F50-1F57;1F59-1F59;1F5B-1F5B;1F5D-1F5D;1F5F-1F7D;1F80-1FB4;1FB6-1FBC;1FBE-1FBE;1FC2-1FC4;1FC6-1FCC;1FD0-1FD3;1FD6-1FDB;1FE0-1FEC;1FF2-1FF4;1FF6-1FFC;20D0-20DC;20E1-20E1;2126-2126;212A-212B;212E-212E;2180-2182;3005-3005;3007-3007;3021-302F;3031-3035;3041-3094;3099-309A;309D-309E;30A1-30FA;30FC-30FE;3105-312C;4E00-9FA5;AC00-D7A3;";

fn in_ranges(cp: u32, ranges: &str) -> bool {
    for entry in ranges.split(';') {
        if entry.is_empty() {
            continue;
        }
        let (lo, hi) = match entry.split_once('-') {
            Some((a, b)) => (a, b),
            None => (entry, entry),
        };
        let lo = u32::from_str_radix(lo, 16).unwrap_or(0);
        let hi = u32::from_str_radix(hi, 16).unwrap_or(0);
        if cp >= lo && cp <= hi {
            return true;
        }
    }
    false
}

fn encode_cp(cp: u32, out: &mut String) {
    if cp <= 0xFFFF {
        out.push_str(&format!("_x{cp:04X}_"));
    } else {
        out.push_str(&format!("_x{cp:08X}_"));
    }
}

/// .NET XmlConvert.EncodeName. Characters outside the name tables become
/// `_xXXXX_` (eight hex digits above the BMP); an underscore that introduces
/// an `_xHHHH_` or `_xHHHHHHHH_` sequence is itself escaped as `_x005F_`.
pub fn encode_name(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    for (i, &c) in chars.iter().enumerate() {
        if c == '_' && introduces_escape(&chars, i) {
            out.push_str("_x005F_");
            continue;
        }
        let cp = c as u32;
        let allowed = if i == 0 {
            in_ranges(cp, ENC_START_RANGES)
        } else {
            in_ranges(cp, ENC_REST_RANGES)
        };
        if allowed {
            out.push(c);
        } else {
            encode_cp(cp, &mut out);
        }
    }
    out
}

fn introduces_escape(chars: &[char], underscore: usize) -> bool {
    let x_pos = underscore + 1;
    if x_pos >= chars.len() || (chars[x_pos] != 'x' && chars[x_pos] != 'X') {
        return false;
    }
    let mut hex_count = 0usize;
    let mut pos = x_pos + 1;
    while pos < chars.len() && chars[pos].is_ascii_hexdigit() && hex_count < 9 {
        hex_count += 1;
        pos += 1;
    }
    if hex_count != 4 && hex_count != 8 {
        return false;
    }
    pos < chars.len() && chars[pos] == '_'
}

// ---------------------------------------------------------------------------
// Parser
// ---------------------------------------------------------------------------

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn starts_with(&self, s: &str) -> bool {
        let mut p = self.pos;
        for c in s.chars() {
            if self.chars.get(p) != Some(&c) {
                return false;
            }
            p += 1;
        }
        true
    }

    fn advance(&mut self, n: usize) {
        self.pos = (self.pos + n).min(self.chars.len());
    }

    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn err(&self, msg: &str) -> XmlError {
        XmlError::Xml(format!("{msg} Line {}, position {}.", 1, self.pos + 1))
    }

    fn parse_document_into(&mut self, doc: &mut XmlDocument) -> Result<(), XmlError> {
        self.skip_ws();
        if self.starts_with("<?xml") {
            let after = self.chars.get(self.pos + 5).copied();
            if matches!(after, Some(c) if c.is_whitespace() || c == '?') {
                self.parse_declaration(doc)?;
            }
        }

        loop {
            self.skip_ws();
            match self.peek() {
                None => break,
                Some('<') => {
                    if self.starts_with("<!--") {
                        let comment = self.parse_comment()?;
                        if doc.root.is_none() {
                            doc.prolog.push(XmlNode::Comment(comment));
                        } else {
                            doc.epilog.push(XmlNode::Comment(comment));
                        }
                    } else if self.starts_with("<?") {
                        self.skip_processing_instruction()?;
                    } else if self.starts_with("<!DOCTYPE") {
                        self.skip_doctype()?;
                    } else if self.starts_with("</") {
                        return Err(self.err("Unexpected end tag."));
                    } else if doc.root.is_some() {
                        return Err(self.err("Multiple root elements."));
                    } else {
                        let el = self.parse_element()?;
                        doc.root = Some(el);
                    }
                }
                Some(_) => {
                    if doc.root.is_none() {
                        return Err(self.err("Root element is missing."));
                    }
                    return Err(self.err("Unexpected content after the root element."));
                }
            }
        }

        if doc.root.is_none() {
            return Err(self.err("Root element is missing."));
        }
        Ok(())
    }

    fn parse_declaration(&mut self, doc: &mut XmlDocument) -> Result<(), XmlError> {
        self.advance(5);
        let mut version = String::new();
        let mut encoding = None;
        let mut standalone = None;
        loop {
            self.skip_ws();
            if self.starts_with("?>") {
                self.advance(2);
                break;
            }
            let name = self.read_pseudo_attr_name()?;
            self.skip_ws();
            if self.peek() != Some('=') {
                return Err(self.err("Expected '=' in XML declaration."));
            }
            self.pos += 1;
            self.skip_ws();
            let quote = match self.peek() {
                Some(q @ ('"' | '\'')) => {
                    self.pos += 1;
                    q
                }
                _ => return Err(self.err("Expected quote in XML declaration.")),
            };
            let mut value = String::new();
            loop {
                match self.peek() {
                    Some(c) if c == quote => {
                        self.pos += 1;
                        break;
                    }
                    Some(c) => {
                        value.push(c);
                        self.pos += 1;
                    }
                    None => return Err(self.err("Unterminated XML declaration.")),
                }
            }
            match name.as_str() {
                "version" => version = value,
                "encoding" => encoding = Some(value),
                "standalone" => standalone = Some(value),
                _ => return Err(self.err("Invalid attribute in XML declaration.")),
            }
        }
        if version.is_empty() {
            return Err(self.err("XML declaration is missing version."));
        }
        // Declaration is attached immediately; a later parse error leaves it
        // behind, like XmlDocument.Load does.
        doc.declaration = Some(XmlDeclaration {
            version,
            encoding,
            standalone,
        });
        Ok(())
    }

    fn read_pseudo_attr_name(&mut self) -> Result<String, XmlError> {
        let mut name = String::new();
        while let Some(c) = self.peek() {
            if c.is_whitespace() || c == '=' || c == '?' {
                break;
            }
            name.push(c);
            self.pos += 1;
        }
        if name.is_empty() {
            return Err(self.err("Expected name in XML declaration."));
        }
        Ok(name)
    }

    fn parse_comment(&mut self) -> Result<String, XmlError> {
        self.advance(4);
        let mut body = String::new();
        while !self.starts_with("-->") {
            match self.peek() {
                Some(c) => {
                    body.push(c);
                    self.pos += 1;
                }
                None => return Err(self.err("Unterminated comment.")),
            }
        }
        self.advance(3);
        Ok(body)
    }

    fn skip_processing_instruction(&mut self) -> Result<(), XmlError> {
        self.advance(2);
        while !self.starts_with("?>") {
            if self.peek().is_none() {
                return Err(self.err("Unterminated processing instruction."));
            }
            self.pos += 1;
        }
        self.advance(2);
        Ok(())
    }

    fn skip_doctype(&mut self) -> Result<(), XmlError> {
        self.advance(9);
        let mut depth = 0usize;
        loop {
            match self.peek() {
                Some('[') => {
                    depth += 1;
                    self.pos += 1;
                }
                Some(']') => {
                    depth = depth.saturating_sub(1);
                    self.pos += 1;
                }
                Some('>') if depth == 0 => {
                    self.pos += 1;
                    return Ok(());
                }
                Some(_) => self.pos += 1,
                None => return Err(self.err("Unterminated DOCTYPE.")),
            }
        }
    }

    fn parse_element(&mut self) -> Result<Element, XmlError> {
        if self.peek() != Some('<') {
            return Err(self.err("Expected '<'."));
        }
        self.pos += 1;
        let name = self.read_name()?;
        validate_element_name(&name)?;
        let mut attributes: Vec<(String, String)> = Vec::new();

        loop {
            self.skip_ws();
            match self.peek() {
                Some('/') => {
                    self.pos += 1;
                    if self.peek() != Some('>') {
                        return Err(self.err("Expected '>' after '/'."));
                    }
                    self.pos += 1;
                    return Ok(Element {
                        name,
                        attributes,
                        children: Vec::new(),
                        empty_tag: true,
                    });
                }
                Some('>') => {
                    self.pos += 1;
                    break;
                }
                Some(_) => {
                    let attr_name = self.read_name()?;
                    self.skip_ws();
                    if self.peek() != Some('=') {
                        return Err(self.err("Expected '=' after attribute name."));
                    }
                    self.pos += 1;
                    self.skip_ws();
                    let quote = match self.peek() {
                        Some(q @ ('"' | '\'')) => {
                            self.pos += 1;
                            q
                        }
                        _ => return Err(self.err("Expected quoted attribute value.")),
                    };
                    let mut raw = String::new();
                    loop {
                        match self.peek() {
                            Some(c) if c == quote => {
                                self.pos += 1;
                                break;
                            }
                            Some(c) => {
                                raw.push(c);
                                self.pos += 1;
                            }
                            None => return Err(self.err("Unterminated attribute value.")),
                        }
                    }
                    let value = decode_entities(&raw)?;
                    if attributes.iter().any(|(k, _)| k == &attr_name) {
                        return Err(self.err("Duplicate attribute."));
                    }
                    attributes.push((attr_name, value));
                }
                None => return Err(self.err("Unexpected end of file in tag.")),
            }
        }

        let mut children = Vec::new();
        loop {
            match self.peek() {
                None => return Err(self.err("Unexpected end of file; element not closed.")),
                Some('<') => {
                    if self.starts_with("</") {
                        self.advance(2);
                        let close = self.read_name()?;
                        if close != name {
                            return Err(self.err("End tag does not match start tag."));
                        }
                        self.skip_ws();
                        if self.peek() != Some('>') {
                            return Err(self.err("Expected '>' in end tag."));
                        }
                        self.pos += 1;
                        return Ok(Element {
                            name,
                            attributes,
                            children,
                            empty_tag: false,
                        });
                    } else if self.starts_with("<!--") {
                        let comment = self.parse_comment()?;
                        children.push(XmlNode::Comment(comment));
                    } else if self.starts_with("<![CDATA[") {
                        self.advance(9);
                        let mut body = String::new();
                        while !self.starts_with("]]>") {
                            match self.peek() {
                                Some(c) => {
                                    body.push(c);
                                    self.pos += 1;
                                }
                                None => return Err(self.err("Unterminated CDATA section.")),
                            }
                        }
                        self.advance(3);
                        children.push(XmlNode::CData(body));
                    } else if self.starts_with("<?") {
                        self.skip_processing_instruction()?;
                    } else {
                        let child = self.parse_element()?;
                        children.push(XmlNode::Element(child));
                    }
                }
                Some(_) => {
                    let mut raw = String::new();
                    while let Some(c) = self.peek() {
                        if c == '<' {
                            break;
                        }
                        raw.push(c);
                        self.pos += 1;
                    }
                    if raw.contains('&') {
                        let decoded = decode_entities(&raw)?;
                        if decoded.chars().any(|c| !c.is_whitespace()) {
                            children.push(XmlNode::Text(decoded));
                        }
                    } else if raw.chars().any(|c| !c.is_whitespace()) {
                        // XML line-end normalization inside text nodes.
                        let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
                        children.push(XmlNode::Text(normalized));
                    }
                }
            }
        }
    }

    fn read_name(&mut self) -> Result<String, XmlError> {
        let mut name = String::new();
        while let Some(c) = self.peek() {
            if c.is_whitespace() || matches!(c, '/' | '>' | '<' | '=' | '"' | '\'') {
                break;
            }
            name.push(c);
            self.pos += 1;
        }
        if name.is_empty() {
            return Err(self.err("Name cannot be empty."));
        }
        Ok(name)
    }
}

fn decode_entities(raw: &str) -> Result<String, XmlError> {
    let mut out = String::with_capacity(raw.len());
    let chars: Vec<char> = raw.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c != '&' {
            out.push(c);
            i += 1;
            continue;
        }
        let start = i + 1;
        let mut end = start;
        while end < chars.len() && chars[end] != ';' {
            if chars[end] == '&' || chars[end] == '<' {
                return Err(XmlError::Xml("Invalid entity reference.".to_string()));
            }
            end += 1;
        }
        if end >= chars.len() {
            return Err(XmlError::Xml("Unexpected end of entity.".to_string()));
        }
        let entity: String = chars[start..end].iter().collect();
        match entity.as_str() {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                let cp = u32::from_str_radix(&entity[2..], 16)
                    .map_err(|_| XmlError::Xml("Invalid character reference.".to_string()))?;
                let ch = char::from_u32(cp)
                    .ok_or_else(|| XmlError::Xml("Invalid character reference.".to_string()))?;
                out.push(ch);
            }
            _ if entity.starts_with('#') => {
                let cp = u32::from_str_radix(&entity[1..], 10)
                    .map_err(|_| XmlError::Xml("Invalid character reference.".to_string()))?;
                let ch = char::from_u32(cp)
                    .ok_or_else(|| XmlError::Xml("Invalid character reference.".to_string()))?;
                out.push(ch);
            }
            _ => {
                return Err(XmlError::Xml(format!(
                    "Reference to undeclared entity '{entity}'."
                )));
            }
        }
        i = end + 1;
    }
    Ok(out)
}

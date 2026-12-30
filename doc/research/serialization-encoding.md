# Serialization & encoding: C# (.NET 8) → Rust equivalence notes

Primary sources only: dotnet/runtime source, Microsoft Learn, Rust std docs, serde_json and quick-xml source.
Targets: BCU `rust/` replacing the .NET tool's JSON config, XML exports, redirected console output, and string sorting.

---

## 1. System.Text.Json (STJ) vs `serde_json`

### 1.1 Serializer defaults (`JsonSerializerOptions`)

| Setting | .NET 8 default | Source | Rust equivalent |
|---|---|---|---|
| `WriteIndented` | `false` | `JsonSerializerOptions.cs` `_writeIndented` | `serde_json::to_string` compact; `to_string_pretty` for indented |
| `DefaultIgnoreCondition` | `JsonIgnoreCondition.Never` (nulls written) | enum `Never = 0`, `JsonSerializerOptions._defaultIgnoreCondition` | serde writes `None` as `null` by default; `skip_serializing_if = "Option::is_none"` to omit |
| `PropertyNameCaseInsensitive` | `false` | `_propertyNameCaseInsensitive` | serde field names exact; `#[serde(alias = "...")]` |
| `PropertyNamingPolicy` | `null` (PascalCase as declared) | `JsonSerializerOptions.cs` | `#[serde(rename_all = "camelCase")]` or keep names |
| `IncludeFields` | `false` (properties only) | `_includeFields` | serde serializes all fields unless skipped |
| `Encoder` | `null` → `JavaScriptEncoder.Default` | `JsonWriterOptions.cs` | serde_json always escapes per RFC 8259 (no HTML escaping) |
| `IndentCharacter` / `IndentSize` | `' '` / `2` | `JsonConstants.cs` | `PrettyFormatter::new()` → two spaces |
| `NewLine` | `null` → `Environment.NewLine` | `JsonWriterOptions.cs` `s_alternateNewLine` | serde_json pretty always `\n` |
| `MaxDepth` | 64 | `JsonSerializerOptions.cs` | serde_json recursion limit 128 (default) |
| `ReadCommentHandling` | `Disallow` | source | serde_json rejects comments |
| `AllowTrailingCommas` | `false` | `_allowTrailingCommas` | serde_json rejects trailing commas |
| `NumberHandling` | `Strict` | source | serde_json strict numbers |

`JsonSerializerDefaults.Web` (used by ASP.NET) flips: `PropertyNameCaseInsensitive = true`, `PropertyNamingPolicy = CamelCase`, `NumberHandling = AllowReadingFromString` (`JsonSerializerOptions.cs` `if (defaults == JsonSerializerDefaults.Web)`).

`JsonIgnoreCondition` (`System.Text.Json.Serialization`): `Never = 0` (default, always serialize), `Always = 1`, `WhenWritingDefault = 2`, `WhenWritingNull = 3`, `WhenWriting = 4`, `WhenReading = 5` (Learn: `JsonIgnoreCondition` enum).
Link: <https://learn.microsoft.com/en-us/dotnet/api/system.text.json.serialization.jsonignorecondition?view=net-8.0>

### 1.2 Pretty printing shape

`JsonWriterOptions` (Writer/`JsonWriterOptions.cs`): `Indented` false; `IndentCharacter = ' '`; `IndentSize = 2`, allowed range 0–127; `NewLine` must be `"\n"` or `"\r\n"` or null (null → `Environment.NewLine`).
`Utf8JsonWriter.WriteEndIndented` calls `WriteEndMinimized` when the container is empty → **empty `{}` and `[]` are not expanded to multi-line**.
Rust: `serde_json::to_string_pretty` emits `{\n  "a": 1\n}` with `": "` separator and `\n` line endings; empty object prints `{}` (PrettyFormatter `has_value == false` skips newline).
Mismatch to patch if byte-identical output is required: STJ on Windows uses `\r\n` in `NewLine` default; serde_json uses `\n`.

### 1.3 String escaping

STJ `JavaScriptEncoder.Default` (source `System.Text.Encodings.Web`):
- Allow-range: Basic Latin only; `forbidHtmlSensitiveCharacters: true`.
- Escapes: `"` → `\u0022` (not `\"`), `\` → `\\`, `<` `>` `&` `'` `+` as `\uXXXX`, control chars `\b \t \n \f \r` as short escapes, other Cc/Cs/Co/Cn/Zs (except U+0020)/Zl/Zp as `\uXXXX`.
- Hex uppercase; astral chars as surrogate pair `\uD83D\uDE00`.
- `/` is **not** escaped.
- `UnsafeRelaxedJsonEscaping`: leaves HTML-sensitive chars unchanged, emits `\"` for quote; **not** a drop-in for STJ default output.

`serde_json` (ser.rs `ESCAPE` table, `format_escaped_str_contents`):
- Escapes only: `"` → `\"`, `\` → `\\`, `\b \t \n \f \r`, and remaining `0x00–0x1F` → `\u00XX` (**lowercase hex** via `HEX_DIGITS = b"0123456789abcdef"`).
- `/`, `<`, `>`, `&`, `'`, `+`, non-ASCII are written literally as UTF-8.
To match STJ default bytes, use `serde_json::Serializer::with_formatter` + custom `Formatter::write_string_fragment` / `write_char_escape`, or a custom `Serializer` wrapper. ASCII-only STJ-like output also needs escaping every char above U+007F.

### 1.4 Enums

`JsonStringEnumConverter(JsonNamingPolicy? namingPolicy = null, bool allowIntegerValues = true)` (Serialization/`JsonStringEnumConverter.cs`):
- Serializes enum as its name string; reads case-insensitively.
- Integer values still accepted on read when `allowIntegerValues` true (default); undefined values are written as numbers when allowed.
- `[Flags]` combinations: `EnumConverter.cs` builds combined name text (comma-separated flags) or falls back to number if no name maps.
- Generic `JsonStringEnumConverter<TEnum>` exists (.NET 8) and is trimming-friendly.

`serde_json`: derive `Serialize`/`Deserialize` writes variant name as string by default (unit variants); integer representation requires `#[serde(rename = "0")]` or custom impl. Case-insensitive read: `#[serde(alias = "...")]` or custom `Deserialize`. `#[serde(rename_all = "camelCase")]` mirrors `JsonNamingPolicy.CamelCase`.
If the .NET tool uses default enum handling (no `JsonStringEnumConverter`), enums serialize as **numbers**; Rust needs `#[repr(i32)]` + `#[serde(into = "i32", from = "i32")]` or `serde_repr`.

### 1.5 Numbers, dates, special values

- `double`: STJ `Utf8JsonWriter.WriteNumberValue(double)` remark: "Writes the double using the default StandardFormat on .NET Core 3 or higher and 'G17' on any other framework." On .NET 8 that is shortest round-trip (Ryu/dragonbox-family), e.g. `1.0` serializes as `1` (no forced `.0`). `float`/`double` NaN and ±Infinity are written as **strings** `"NaN"`, `"Infinity"`, `"-Infinity"` (`JsonConstants.cs` `WriteFloatingPointConstant` → `WriteNumberValueAsStringUnescaped`); JSON has no numeric NaN/Inf.
- `serde_json`: `1.0f64` serializes as `1.0` (always a decimal point for integral floats); non-finite floats serialize as `null` by default (`ser.rs` `FpCategory::Nan | Infinite => write_null`). Mismatches to normalize explicitly.
- `decimal`: STJ writes JSON number with full precision (`WriteNumberValue(decimal)`); `serde_json` has no decimal type — use `rust_decimal` with `serde-with-str` or string.
- `DateTime`: STJ writes ISO 8601-1:2019 extended profile (`JsonWriterHelper.Date.cs`): `YYYY-MM-DDThh:mm:ss[.fffffff][Z|±hh:mm]`. Format is `"O"` then `TrimDateTimeOffset`: trailing fractional zeros trimmed, decimal omitted if all zero; `Z` for `DateTimeKind.Utc`, offset for `Local`/`DateTimeOffset`, none for `Unspecified`. Example from Learn: `2019-07-26T16:59:57-05:00`.
- Deserialization: STJ accepts only that ISO profile by default (Learn `datetime/system-text-json-support`). Rust `chrono` `DateTime<Utc>` serializes `Z` suffix and fractional seconds always present by default → configure `serde(with)` or use `time` with `well_known::Rfc3339` and strip fractions if exact parity is required.
- `TimeSpan`: `TimeSpanConverter.cs` writes constant format `c`: `[-][d.]hh:mm:ss[.fffffff]` (max length 26).
- `DateOnly` / `TimeOnly` (.NET 6+): `yyyy-MM-dd` / `HH:mm:ss[.fffffff]`.

### 1.6 Custom converters (STJ) → serde hooks

| STJ | Purpose | serde equivalent |
|---|---|---|
| `JsonConverter<T>.Read/Write` | arbitrary wire shape | `Serialize`/`Deserialize` impl or `#[serde(with = "module")]` |
| `JsonConverterFactory` | open generic | `#[serde(bound = "...")]` or wrapper |
| `[JsonPropertyName]` | rename one field | `#[serde(rename = "...")]` |
| `[JsonIgnore]` | drop field | `#[serde(skip)]` |
| `[JsonPropertyOrder]` | integer order (default 0; lower first; stable for ties) | serde outputs declaration order; reorder struct fields or custom serialize |
| `[JsonNumberHandling]` | strings as numbers | custom deserializer / `serde_with` |

STJ property order: declaration order unless `JsonPropertyOrderAttribute`/`JsonPropertyInfo.Order` set (source `Serialization/Metadata/JsonPropertyInfo.cs` `Order` mapped from attribute; `JsonTypeInfo` sorts by order). serde_json struct order = field declaration order. `serde_json::Map` default is `BTreeMap` (sorted keys); enable `preserve_order` feature to get insertion-ordered `IndexMap`.
Sources: <https://docs.rs/serde_json/1/serde_json/ser/trait.Formatter.html>, <https://docs.rs/serde_json/1/serde_json/#feature-flags>.

---

## 2. XmlSerializer shape vs `quick-xml`

### 2.1 What `XmlSerializer` emits by default

From `System.Private.Xml/src/System/Xml/Serialization/XmlSerializer.cs`:
- `s_writerSettings = new XmlWriterSettings { Encoding = new UTF8Encoding(false), Indent = true }` → **UTF-8 without BOM**, indented.
- `DefaultNamespaces`: `xsi` = `http://www.w3.org/2001/XMLSchema-instance`, `xsd` = `http://www.w3.org/2001/XMLSchema` (emitted when needed).
- `Serialize(Stream, ...)` / `Serialize(TextWriter, ...)` call `XmlWriter.Create(stream/writer, s_writerSettings)`.
- Root element name = class name; namespaces from `[XmlRoot(Namespace=...)]`; properties/fields become elements in declaration order; public fields/properties only; `[XmlElement]`, `[XmlAttribute]`, `[XmlArray]`, `[XmlArrayItem]`, `[XmlIgnore]`, `[XmlText]`, `[XmlAnyElement]` alter shape.
- Arrays: `[XmlArray]` changes wrapper element name from the field name (e.g. `OrderedItems` → `Items`); without it, the array itself is a repeated element with the class element name, each item as `[XmlArrayItem]`/type name. Learn `XmlSerializer` example: `<Items>` wrapper containing `<OrderedItem>` children.
- `null` reference field/property: omitted; `[XmlElement(IsNullable = true)]` writes `<Field xsi:nil="true" />`.
- Value types always written; `[DefaultValue]` suppresses default-valued members.
- Escaping: `XmlEncodedRawTextWriter.cs` escapes `& < > " '` per context; invalid XML chars → character references/thrown if `CheckCharacters` true (default); CR/LF normalized to `\n` in text; `\r` as `&#xD;` in attributes.

`XmlWriterSettings.Initialize()` (Core/`XmlWriterSettings.cs`) raw defaults for a hand-built `XmlWriter`: `Encoding = UTF-8`, `OmitXmlDeclaration = false`, `NewLineHandling = Replace`, `NewLineChars = Environment.NewLine`, `Indent = false` (serializer overrides to true), `IndentChars = "  "`, `NewLineOnAttributes = false`, `CloseOutput = false`, `ConformanceLevel = Document`, `WriteEndDocumentOnClose = true`.
Declaration text from `WriteXmlDeclaration`/`XmlEncodedRawTextWriter`: `<?xml version="1.0" encoding="utf-8"?>` (Stream + `UTF8Encoding(false)`), `<?xml version="1.0" encoding="utf-16"?>` when serializing to a `TextWriter` (e.g. `StringWriter`), with ` standalone="yes"`/`"no"` only when `XmlWriterSettings.Standalone` is set.

### 2.2 `quick-xml` (master) and hand writer

- `quick_xml::se::to_string(&value)` → `String` (UTF-8 text, **no XML declaration**); `to_writer(w, &value)` same; `to_writer_with_root`/`to_string_with_root` set root tag name. Field rules via serde attributes: `#[serde(rename = "@attr")]` for attributes, `#[serde(rename = "$text")]` for text content; elements are nested tags. There is no `[XmlRoot]`-style namespace emission — write `xmlns` attrs explicitly as `@xmlns`.
- `Serializer::new(&mut writer)`; indentation is controlled on `Writer`: `Writer::new_with_indent(inner, indent_char, indent_size)` (e.g. `(' ', 2)`), not in `se::Serializer`; `se::Serializer` uses `Writer` via `Indentation`.
- `Writer::write_event` writes raw `Event::Decl(BytesDecl::new("1.0", Some("utf-8"), None))`, `Event::Start`, `Event::Text`, etc. Indentation applied to Start/End/Empty events; text is not indented by default. `Writer::new_with_indent(out, ' ', 2)` takes `indent_char: char, indent_size: usize` (source `writer.rs`).
- Escaping: `BytesText::new(s)` does **not** escape; `BytesText::from_escaped(s)` assumes already escaped. Use `quick_xml::escape::escape(s)` for both text and attributes: replaces `< > & ' "` and `\r` → `&lt; &gt; &amp; &apos; &quot; &#13;`. `partial_escape` escapes only `< > &` (and `\r`) — leaves quotes, valid in text content but not attributes.
- `quick_xml` writes no BOM unless you emit `UTF8_BOM` (`crate::encoding::UTF8_BOM = [0xEF, 0xBB, 0xBF]`) yourself.
- To match `XmlSerializer` byte-for-byte: write declaration manually (`<?xml version="1.0" encoding="utf-8"?>`), `Writer::new_with_indent(out, ' ', 2)`, escape text with full `escape`, attributes with full `escape`, emit `xsi:nil="true"` + `xmlns:xsi` only when needed, and preserve declaration order.

Sources: `quick-xml/src/se/mod.rs`, `writer.rs`, `events/mod.rs`, `escape.rs`; <https://docs.rs/quick-xml/latest/quick_xml/>.

---

## 3. Redirected console, encodings, BOM, CRLF

### 3.1 What .NET does

- `Console.OutputEncoding` (System.Console/`Console.cs`): lazily `ConsolePal.OutputEncoding`.
  - Windows (`ConsolePal.Windows.cs`): `EncodingHelper.GetSupportedConsoleEncoding((int)GetConsoleOutputCP())` — the active console output code page (typically OEM 437/850, 65001 if chcp'd). Setting it calls `SetConsoleOutputCP(enc.CodePage)` unless code page is 1200 (`Encoding.Unicode`), then resets `s_out`/`s_error` if not redirected.
  - Unix (`ConsolePal.Unix.cs`): reads terminal encoding; `SetConsoleOutputEncoding` is a no-op; terminal output writes UTF-8.
  - With no console / invalid handle, Windows `GetConsoleOutputCP()` returns 0 and the helper falls back to a default supported encoding (UTF-8/console default); the practical answer is: **do not assume a fixed code page**, read `Console.OutputEncoding.CodePage`.
- `Console.Out` writer (`Console.cs` `CreateOutputWriter`): `new StreamWriter(stream, encoding: OutputEncoding.RemovePreamble(), bufferSize: WriteBufferSize, leaveOpen: true) { AutoFlush = true }` wrapped in `TextWriter.Synchronized`. **`RemovePreamble()` strips the BOM** — `Console.Out` never writes a BOM even if `OutputEncoding` is `Encoding.UTF8` or `Encoding.Unicode`.
- Redirected stdout (`Console.IsOutputRedirected == true`): .NET still uses `OutputEncoding` (the console code page) to encode; if the parent set `Console.OutputEncoding = Encoding.UTF8` the redirected bytes are UTF-8 without BOM; if left default on Windows they are the OEM code page bytes.
- `Environment.NewLine`: `"\r\n"` on Windows, `"\n"` on Unix (`TextWriter.CoreNewLine`, `Environment.NewLineConst`). `Console.WriteLine` writes that, independent of encoding. So on Windows redirected output has CRLF even when the byte encoding is UTF-8.
- `Encoding.Unicode` = `UnicodeEncoding.s_littleEndianDefault`: code page 1200, UTF-16LE, **getter preamble `FF FE`** (`GetPreamble()` returns `{0xFF, 0xFE}`). `Encoding.GetBytes()` does **not** prepend the preamble; only a writer that explicitly writes `GetPreamble()` does (e.g. `StreamWriter` when constructed with `Encoding.Unicode`).
- `Encoding.UTF8` = `UTF8Encoding.s_default` = `new UTF8EncodingSealed(encoderShouldEmitUTF8Identifier: true)` → `GetPreamble()` returns `EF BB BF`. Again `GetBytes` never adds it.
- `new UTF8Encoding(false)` → no BOM (`encoderShouldEmitUTF8Identifier: false`); `new UTF8Encoding(true)` → BOM. Throw-on-invalid-bytes is the second ctor arg (default `false`, i.e. replacement fallback; `StreamWriter` default uses throw-on-invalid true internally via `EncodingCache.UTF8NoBOM`).

### 3.2 Premise correction: `StreamWriter` default is UTF-8 **without** BOM

Modern .NET (Core 2.1+ / .NET 8) `StreamWriter` (`System.Private.CoreLib/src/System/IO/StreamWriter.cs`) uses `private static Encoding UTF8NoBOM => EncodingCache.UTF8NoBOM` for every constructor that does not take an encoding or that takes a path/stream/append flag. It is **not** `Encoding.UTF8`; there is no BOM. `_haveWrittenPreamble` is set true when appending to a non-empty seekable stream, and `_encoding.Preamble` is written only on first flush when not yet written.
`File.WriteAllText(path, text)` likewise documents UTF-8 **without BOM** (Learn). To get a BOM you must pass `new UTF8Encoding(true)` / `Encoding.UTF8` explicitly to the ctor or call `File.WriteAllText(path, text, Encoding.UTF8)`. (`Encoding.UTF8.GetBytes` still never includes it.)

### 3.3 Rust raw stdout bytes

Rust's `std::io::stdout()` is a raw byte sink (`Stdout::write_all(&[u8])`); no encoding, BOM, or newline translation happens. `println!` writes `\n` only, always LF on every platform (no CRLF translation on Windows). To mirror .NET exactly:
- Pick encoding explicitly: `String::into_bytes()` for UTF-8; for UTF-16LE (`Encoding.Unicode`) use `s.encode_utf16().flat_map(u16::to_le_bytes)` and prepend `[0xFF, 0xFE]` only where the .NET side would have written a preamble.
- For Windows console code page parity, call `GetConsoleOutputCP()` via `windows-sys` and convert (e.g. `encoding_rs` has no OEM 437/850 encoders; use `oem_cp`/`codepage` crate or `WideCharToMultiByte`) — or, simpler and recommended for BCU, set the .NET side to `Console.OutputEncoding = new UTF8Encoding(false)` and emit UTF-8 bytes with `\n` from Rust, or emit `\r\n` explicitly (`b"\r\n"`) where .NET `Console.WriteLine` produced CRLF on Windows. Rust `print!` never translates; write explicit `\r\n` if byte parity is required.

---

## 4. Culture comparison: InvariantCulture vs OrdinalIgnoreCase, Rust approximation

`StringComparison` values (Learn): `CurrentCulture=0`, `CurrentCultureIgnoreCase=1`, `InvariantCulture=2`, `InvariantCultureIgnoreCase=3`, `Ordinal=4`, `OrdinalIgnoreCase=5`.

- `InvariantCultureIgnoreCase` uses ICU/NLS **culture collation** (case-insensitive linguistic compare): `"æ"` equals `"ae"` under some collations, `"ß"` vs `"ss"` yields equality under ICU invariant collation, accents and case are secondary/tertiary weights. (Learn `StringComparison` docs: linguistic comparisons depend on culture; `InvariantCulture` uses invariant culture's sort rules.)
- `OrdinalIgnoreCase` is a **character-fold**, not a linguistically folded compare: converts each char to uppercase using invariant ordinal casing and compares UTF-16 code units (`Ordinal.cs` → `OrdinalCasing.CompareStringIgnoreCase` under ICU, `NlsCompareStringOrdinalIgnoreCase` on NLS, `InvariantModeCasing` in invariant mode). ASCII `a–z` fold to `A–Z`; source `OrdinalCasing.Icu.cs` `s_basicLatin`: U+00B5 `µ` maps to U+039C `Μ` (Greek Mu), U+00DF `ß` stays `ß` (no expansion to SS), U+00FF `ÿ` maps to U+0178 `Ÿ`; BMP pages are filled lazily via ICU `InitOrdinalCasingPage` (simple uppercase, one UTF-16 unit per unit — no multi-char expansions). Therefore **`OrdinalIgnoreCase` never matches `ß` with `ss`**, while ICU linguistic `InvariantCultureIgnoreCase` generally does.
- Named quirk confirmed by Learn's `StringComparison` example: under `InvariantCultureIgnoreCase`, `"i"` ≠ `"İ"` (U+0130) in en-US-collation examples; and Turkish dotless `ı` (U+0131) vs `i`/`I` differs by culture. In ordinal mode `ı` simple-uppercases to `I` via ICU (page 1), so `"ı".Equals("I", OrdinalIgnoreCase)` is true on ICU, whereas linguistic invariant comparison treats `ı` as a distinct letter. Pick one rule per use site and mirror it.

Rust approximation:
- `a.eq_ignore_ascii_case(b)` = ASCII-only A–Z fold — **not** .NET `OrdinalIgnoreCase` for non-ASCII (µ, ı, accented letters).
- Emulate .NET ICU `OrdinalIgnoreCase`: compare per UTF-16 code unit or per char after `char::to_uppercase()` simple mapping; note Rust `char::to_uppercase()` implements Unicode SpecialCasing **full** mappings (`ß` → `"SS"`, `ﬁ` → `"FI"`), which **differs** from .NET's single-unit simple uppercase fold. For exact `.NET OrdinalIgnoreCase`, restrict to 1:1 mappings: `let up = c.to_uppercase().next().filter(|_| c.to_uppercase().nth(1).is_none())`, or use ICU4X `icu_casemap` simple uppercase; or normalize both sides through Unicode `CaseFolding.txt` **C+S** (not F) which is single-char.
- Emulate `InvariantCultureIgnoreCase` (sort/equality): ICU4X `icu_collator` with `CollatorOptions::default()` plus `strength = secondary` and `case_level = off` on root locale, or `unicase`/`caseless` for simple folding (these do not replicate ICU collation weights exactly). For BCU's sorting, replacing .NET `InvariantCultureIgnoreCase` with `to_lowercase()` + `Ord` is an approximation and should be flagged as a behavioural change, not parity.

Sources: `System.Private.CoreLib/src/System/Globalization/{Ordinal.cs,OrdinalCasing.Icu.cs}`; <https://learn.microsoft.com/en-us/dotnet/api/system.stringcomparison?view=net-8.0>; <https://learn.microsoft.com/en-us/dotnet/standard/base-types/best-practices-strings>; <https://doc.rust-lang.org/std/primitive.char.html#method.to_uppercase>.

---

## 5. `double.ToString(InvariantCulture)` and DateTime format vs Rust

### 5.1 Doubles

- .NET 8 `double.ToString()` / `ToString(CultureInfo.InvariantCulture)` uses the **"G"** general format with no precision specifier = **shortest round-trippable** representation (Core 3.0+; Ryu/dragonbox-family algorithm). Documented: "On .NET Core 3.0 and later, 'R' / default uses the fewest significant digits", and `Standard numeric format strings` "G": fixed-point or scientific depending on magnitude; example `-1.234567890e-25` → `-1.23456789E-25`; exponent has a **minimum of two digits** (differs from "E" which uses three). General format switches to scientific when the exponent is less than -4 or the magnitude reaches 1e16 (matching the shortest-digit form); `double.ToString()` of `1E23` is `"1E+23"`, `9007199254740996.0` prints `"9007199254740996"` (DoubleTests.cs). Negative zero prints `"-0"` on Core 3.0+. NaN/Infinity → `"NaN"`, `"Infinity"`, `"-Infinity"`; invariant `NegativeSign` `"-"`, decimal separator `"."`, no group separators.
- Rust `f64::to_string()` (`Display`): **shortest round-trip** too (same underlying flt2dec), **always fixed decimal, never scientific notation** for Display (`1e23_f64.to_string()` = `"100000000000000000000000"`); exponent appears only with `{:e}`/`{:E}` or `Debug` (`{:?}` uses `1e16`/`1e-4` thresholds, `core/src/fmt/float.rs` `GeneralFormat::already_rounded_value_should_use_exponential`). NaN/Infinity → `"NaN"`, `"inf"`, `"-inf"` (note `"inf"` not `"Infinity"`). Integral floats print without `.0` (`1.0.to_string() == "1"`), matching .NET `double.ToString()`.
- Parity plan: for .NET `G` scientific thresholds, either keep Rust Display when BCU output is decimal-only, or implement `G`-style: if `abs != 0.0 && (abs < 1e-4 || abs >= 1e16)` format with shortest digits in `{:E}` form, uppercase `E`, explicit `+`/`-` and at least 2 exponent digits (`"1E+23"`, `"1.5E-05"`); replace `"inf"`→`"Infinity"`, `"-inf"`→`"-Infinity"`. Otherwise `x.to_string()` already matches fixed shortest for the decimal range; strip the scientific branch from `{:E}` only when the threshold applies.

### 5.2 DateTime format strings

Invariant `DateTimeFormatInfo` patterns (documented values; `DateTimeFormatInfo.InvariantInfo`): `ShortDatePattern = "MM/dd/yyyy"`, `LongTimePattern = "HH:mm:ss"`, `ShortTimePattern = "HH:mm"`, `LongDatePattern = "dddd, dd MMMM yyyy"`, `FullDateTimePattern = "dddd, dd MMMM yyyy HH:mm:ss"`, `MonthDayPattern = "MMMM dd"`, `YearMonthPattern = "yyyy MMMM"`, `RFC1123Pattern = "ddd, dd MMM yyyy HH':'mm':'ss 'GMT'"`, `SortableDateTimePattern = "yyyy'-'MM'-'dd'T'HH':'mm':'ss"`, `UniversalSortableDateTimePattern = "yyyy'-'MM'-'dd HH':'mm':'ss'Z'"`.
- `dt.ToString(InvariantCulture)` = `"G"` = `ShortDatePattern + " " + LongTimePattern` → `"MM/dd/yyyy HH:mm:ss"` (e.g. `05/28/2012 11:35:00`). Month names are English invariant (`January`…), day names `Monday`…, era `A.D.`, AM/PM `"AM"`/`"PM"` (invariant `TimeSeparator` `":"`, `DateSeparator` `"/"`).
- `ToString("O"/"o")` (round-trip): `yyyy-MM-ddTHH:mm:ss.fffffff[K]`, always 7 fractional digits, `K` = `Z` for Utc, `±hh:mm` for Local/DateTimeOffset, empty for Unspecified (Learn `standard-date-and-time-format-strings`). `"s"` = `yyyy-MM-ddTHH:mm:ss` (no kind, no fraction). `"u"` = `yyyy-MM-dd HH:mm:ssZ` (no fraction, always Z).
- Rust: `chrono::NaiveDateTime::format("%m/%d/%Y %H:%M:%S")` for invariant G; `%Y-%m-%dT%H:%M:%S%.f` + kind suffix for `O` — note chrono `%.f` prints 3/6/9 digits (Trailing zeros trimmed to 0/3/6/9), **not** fixed 7, and chrono has no `Unspecified` kind; `time` crate uses `format_description!`/`well_known::Rfc3339` (Rfc3339 prints `Z`/offset but variable fraction). To match `"O"` exactly: `format!("{}.{:07}{}", dt.format("%Y-%m-%dT%H:%M:%S"), nanos/100, suffix)` with `nanos = dt.nanosecond()` (chrono gives nanoseconds; .NET ticks = 100 ns, clamp/round to 100 ns). To match STJ dates use `"O"` trimming rule rather than `"O"` verbatim (section 1.5).

Sources: <https://learn.microsoft.com/en-us/dotnet/standard/base-types/standard-numeric-format-strings>; <https://learn.microsoft.com/en-us/dotnet/standard/base-types/standard-date-and-time-format-strings>; <https://learn.microsoft.com/en-us/dotnet/api/system.globalization.datetimeformatinfo?view=net-8.0>; <https://doc.rust-lang.org/std/primitive.f64.html>; <https://docs.rs/chrono/latest/chrono/format/strftime/index.html>.

---

## 6. Encoding.UTF8 BOM vs `new UTF8Encoding(false)` — quick table

| .NET construct | `GetPreamble()` | Writes BOM when used as writer encoding? |
|---|---|---|
| `Encoding.UTF8` / `new UTF8Encoding()` / `new UTF8Encoding(true)` | `EF BB BF` | Yes — `StreamWriter` writes preamble on first flush |
| `new UTF8Encoding(false)` / `StreamWriter(path)` default / `File.WriteAllText(path, s)` | empty | **No** |
| `Encoding.Unicode` (`UnicodeEncoding` LE default) | `FF FE` | Yes (UTF-16LE bytes follow) |
| `new UnicodeEncoding(bigEndian: false, byteOrderMark: false)` | empty | No |
| `Console.Out` (any `OutputEncoding`) | n/a (`RemovePreamble()`) | **No** |
| `XmlSerializer` via Stream/TextWriter (`UTF8Encoding(false)`) | empty | No |
| `XmlWriter` raw default (`XmlWriterSettings.Encoding = UTF-8`) | `EF BB BF` | Yes when writing to Stream |

Rust: `String::into_bytes()` gives UTF-8 without BOM. Add `const UTF8_BOM: &[u8] = &[0xEF, 0xBB, 0xBF];` and write it explicitly where BOM parity is needed. UTF-16LE: `ch.encode_utf16()` per scalar, each `to_le_bytes()`, optional `[0xFF, 0xFE]` prefix. Never let the JSON/XML serializer add a BOM (`serde_json` and `quick-xml` never do).

---

## 7. Parity checklist for the Rust port

1. JSON config read/write: accept PascalCase and camelCase (`#[serde(alias)]` or `rename_all`); preserve nulls vs omitted to match `DefaultIgnoreCondition = Never`; write enums as numbers unless the .NET side used `JsonStringEnumConverter`; emit dates in STJ trimmed ISO format; decide Windows CRLF vs `\n` for pretty output.
2. JSON escaping: default STJ escapes HTML and non-ASCII; if files are consumed by the same tool only, RFC 8259 serde output is semantically identical — document that bytes differ unless a custom `Formatter` is added.
3. XML: `<?xml version="1.0" encoding="utf-8"?>`, two-space indent, UTF-8 no BOM, field order as declared, arrays via repeated element or wrapper matching `[XmlArray]` names, `xsi:nil` only where `[XmlElement(IsNullable = true)]`, escape `& < > " '`, leave `'`/`"` in text escaped only if byte parity required (quick-xml `escape` escapes both; .NET `XmlEncodedRawTextWriter` also escapes `"` in text as `&quot;`).
4. Console: don't write a BOM; if redirected output parity with Windows .NET is wanted decide on encoding (UTF-8 vs OEM code page) and newline (`\r\n` on Windows) explicitly; stdin parsing must strip possible UTF-8/UTF-16 BOM.
5. Floats: shortest round-trip both sides; handle `.0` and NaN/Infinity text differences; .NET `G` scientific thresholds vs Rust Display fixed notation.
6. Strings: replace `.Equals(x, OrdinalIgnoreCase)` with ASCII fold only when inputs are ASCII; implement simple-case fold (not full `to_uppercase`) for non-ASCII parity; replace `InvariantCultureIgnoreCase` ordering with ICU4X collator or accept documented change.

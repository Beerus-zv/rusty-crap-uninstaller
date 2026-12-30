# Generates src/result_win32.rs from source/HelperTools/ResultWin32.cs.
# C# allows duplicate enum values and identifier aliases; Rust enums do not,
# so each enum becomes a newtype over i32 with one named const per member and
# a sorted lookup table for is_defined/from_i32/name.
param(
    [string]$SourcePath = (Join-Path $PSScriptRoot '..\..\..\source\HelperTools\ResultWin32.cs'),
    [string]$OutputPath = (Join-Path $PSScriptRoot '..\src\result_win32.rs')
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$source = [System.IO.File]::ReadAllLines($SourcePath)

function Convert-UInt64ToInt32([uint64]$value) {
    $low = $value -band 0xFFFFFFFFL
    if ($low -ge 0x80000000L) { return [int]($low - 0x100000000L) }
    return [int]$low
}

function Parse-Enum([string]$enumName) {
    $inEnum = $false
    $members = New-Object System.Collections.Generic.List[object]
    $values = @{}

    foreach ($line in $source) {
        if (-not $inEnum) {
            if ($line -match "enum\s+$enumName\b") { $inEnum = $true }
            continue
        }
        if ($line -match '^\s*\}') { break }
        if ($line -match '^\s*([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(.+?),\s*$') {
            $name = $Matches[1]
            $rhs = $Matches[2].Trim()

            if ($rhs -match '^-?\d+$') {
                $value = [int]$rhs
            }
            elseif ($rhs -match '^0x([0-9A-Fa-f]+)$') {
                $raw = [Convert]::ToUInt64($Matches[1], 16)
                $value = Convert-UInt64ToInt32 $raw
            }
            elseif ($rhs -match '^\(int\)\(0x([0-9A-Fa-f]+)L?\s*-\s*0x([0-9A-Fa-f]+)L?\)$') {
                $a = [Convert]::ToUInt64($Matches[1], 16)
                $b = [Convert]::ToUInt64($Matches[2], 16)
                $value = Convert-UInt64ToInt32 ([uint64](($a - $b) -band 0xFFFFFFFFL))
            }
            elseif ($values.ContainsKey($rhs)) {
                $value = $values[$rhs]
            }
            else {
                throw "Unrecognized value '$rhs' for $enumName.$name"
            }

            $values[$name] = $value
            $members.Add([pscustomobject]@{ Name = $name; Value = $value })
        }
    }

    if ($members.Count -eq 0) { throw "No members found for $enumName" }
    return ,$members
}

function Emit-Enum([System.Text.StringBuilder]$sb, [string]$enumName, $members) {
    $struct = $enumName
    [void]$sb.AppendLine("/// Port of the C# ``$enumName`` enum. A newtype is used because C# permits")
    [void]$sb.AppendLine("/// duplicate values and identifier aliases, which a Rust enum cannot represent.")
    [void]$sb.AppendLine("#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]")
    [void]$sb.AppendLine("pub struct $struct(pub i32);")
    [void]$sb.AppendLine("")
    [void]$sb.AppendLine("impl $struct {")
    $constUpper = $enumName.ToUpperInvariant()
    foreach ($m in $members) {
        [void]$sb.AppendLine("    pub const $($m.Name): $struct = $struct($($m.Value));")
    }
    [void]$sb.AppendLine("}")
    [void]$sb.AppendLine("")

    # First declared name wins for duplicate values, matching Enum.GetName's
    # first-match behaviour; unique values keep their single name.
    $unique = @{}
    $order = New-Object System.Collections.Generic.List[int]
    foreach ($m in $members) {
        if (-not $unique.ContainsKey($m.Value)) {
            $unique[$m.Value] = $m.Name
            $order.Add($m.Value)
        }
    }
    $sorted = $order | Sort-Object
    [void]$sb.AppendLine("static ${constUpper}_NAMES: &[(i32, &str)] = &[")
    foreach ($v in $sorted) {
        $name = $unique[$v]
        [void]$sb.AppendLine("    ($v, `"$name`"),")
    }
    [void]$sb.AppendLine("];")
    [void]$sb.AppendLine("")
    [void]$sb.AppendLine("impl $struct {")
    [void]$sb.AppendLine("    /// True when the value corresponds to a named C# enum member.")
    [void]$sb.AppendLine("    pub fn is_defined(self) -> bool {")
    [void]$sb.AppendLine("        ${constUpper}_NAMES.binary_search_by_key(&self.0, |&(v, _)| v).is_ok()")
    [void]$sb.AppendLine("    }")
    [void]$sb.AppendLine("")
    [void]$sb.AppendLine("    /// Returns the value only when it is a defined member, like Enum.IsDefined.")
    [void]$sb.AppendLine("    pub fn from_i32(value: i32) -> Option<Self> {")
    [void]$sb.AppendLine("        let code = Self(value);")
    [void]$sb.AppendLine("        if code.is_defined() { Some(code) } else { None }")
    [void]$sb.AppendLine("    }")
    [void]$sb.AppendLine("")
    [void]$sb.AppendLine("    /// Matches C# Enum.ToString(): member name when defined, decimal value otherwise.")
    [void]$sb.AppendLine("    pub fn name(self) -> String {")
    [void]$sb.AppendLine("        match ${constUpper}_NAMES.binary_search_by_key(&self.0, |&(v, _)| v) {")
    [void]$sb.AppendLine("            Ok(index) => ${constUpper}_NAMES[index].1.to_owned(),")
    [void]$sb.AppendLine("            Err(_) => self.0.to_string(),")
    [void]$sb.AppendLine("        }")
    [void]$sb.AppendLine("    }")
    [void]$sb.AppendLine("}")
    [void]$sb.AppendLine("")
    [void]$sb.AppendLine("impl std::fmt::Display for $struct {")
    [void]$sb.AppendLine("    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {")
    [void]$sb.AppendLine("        f.write_str(&self.name())")
    [void]$sb.AppendLine("    }")
    [void]$sb.AppendLine("}")
    [void]$sb.AppendLine("")
    [void]$sb.AppendLine("impl From<$struct> for i32 {")
    [void]$sb.AppendLine("    fn from(code: $struct) -> i32 { code.0 }")
    [void]$sb.AppendLine("}")
    [void]$sb.AppendLine("")
}

$sb = New-Object System.Text.StringBuilder
[void]$sb.AppendLine("// @generated by tools/generate_result_win32.ps1 from source/HelperTools/ResultWin32.cs.")
[void]$sb.AppendLine("// Do not edit by hand; re-run the generator when the source enum changes.")
[void]$sb.AppendLine("#![allow(non_upper_case_globals)]")
[void]$sb.AppendLine("")

$resultWin32 = Parse-Enum 'ResultWin32'
$resultCom = Parse-Enum 'ResultCom'

Emit-Enum $sb 'ResultWin32' $resultWin32
Emit-Enum $sb 'ResultCom' $resultCom

$utf8 = New-Object System.Text.UTF8Encoding($false)
$outDir = Split-Path -Parent $OutputPath
if (-not (Test-Path $outDir)) { New-Item -ItemType Directory -Path $outDir | Out-Null }
[System.IO.File]::WriteAllText($OutputPath, $sb.ToString(), $utf8)

Write-Output ("Generated {0}: ResultWin32={1} members, ResultCom={2} members" -f $OutputPath, $resultWin32.Count, $resultCom.Count)

//! Vue JSON compacte et réversible, conçue ici sans reprendre le code d'un autre outil.
//!
//! Un document JSON (objet, tableau, ou suite de lignes JSON) est réécrit en lignes indentées.
//! Les clés et les chaînes sûres restent nues. Un tableau d'objets assez grand devient une table :
//! un en-tête unique, des valeurs communes ou majoritaires factorisées, une ligne par objet.
//!
//! ```text
//! [lm-resizer compact JSON v1: …; exact original: lm-resizer tee read 98a109ff03dd. Tables: …]
//! # columns: id status region retries
//! # every row: region=eu-west
//! # default: status=ok retries=0
//! # rows: id
//! JOB-0000
//! JOB-0167 status=failed retries=3
//! ```
//!
//! Grammaire, ligne par ligne, deux espaces par niveau :
//! - membre d'objet : `clé: valeur`, ou `clé:` suivi d'un bloc au niveau suivant ;
//! - élément de liste : `- valeur`, ou `-` suivi d'un bloc ;
//! - table : `# columns:` (ordre des clés ; `*` en tête = clé de membre, la table rend alors un
//!   objet ; `a.b` = clé `b` de l'objet `a` déclaré par `# objects:`), puis facultatifs
//!   `# objects:`, `# prefix:` (préfixe omis des cellules d'une colonne), `# every row:` et
//!   `# default:` (paires `clé=valeur`), enfin `# rows:` (colonnes positionnelles) et une ligne par
//!   objet : ses cellules positionnelles, puis `clé=valeur` pour chaque écart au défaut ;
//!   `~` = clé absente ; `= valeur` = élément gardé tel quel à sa place (pas un objet, ou clés
//!   dans un ordre que la table ne peut pas rendre) ;
//! - valeur : nombre (lexème d'origine), `true`/`false`/`null`, chaîne nue, sinon JSON standard
//!   (chaîne entre guillemets, objet ou tableau minifié). Une chaîne n'est nue que si elle ne
//!   peut se lire ni comme nombre, littéral ou absence, ni contenir un séparateur de la grammaire.
//!
//! Garantie : `encode` décode sa propre vue et compare le résultat à la valeur analysée, ordre
//! des clés compris ; au moindre écart il renonce. La vue rend les mêmes données, pas les mêmes
//! octets : les octets exacts restent dans l'archive `tee`, dont l'en-tête donne la commande.
//! Un document à clés dupliquées est refusé : la valeur analysée en perdrait une.

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

/// Début de l'en-tête de toute vue produite ici ; sert aussi à la reconnaître.
pub const HEADER_PREFIX: &str = "[lm-resizer compact JSON v1";
const RECOVERY_PREFIX: &str = "exact original: lm-resizer tee read ";
const MIN_TABLE_ROWS: usize = 3;
/// Préfixe commun factorisé : assez long pour payer sa ligne d'en-tête et ne jamais masquer un
/// identifiant court (`src/module-`, `JOB-`) dont la valeur entière doit rester lisible.
const MIN_PREFIX_CHARS: usize = 16;
const MAX_OBJECT_DEPTH: usize = 3;
/// Au-delà, le coût du double rendu n'est plus justifié pour une sortie de commande.
const MAX_INPUT_BYTES: usize = 16 << 20;
const INDENT: &str = "  ";
const KEY_COLUMN: &str = "*";

/// Identifiant `tee` des octets bruts : préfixe de leur SHA-256, comme l'archive l'écrit.
pub fn tee_id(raw: &[u8]) -> String {
    format!("{:x}", Sha256::digest(raw))[..12].to_string()
}

/// Formes employées par une vue : l'en-tête n'explique que celles-là.
#[derive(Default, Clone, Copy)]
struct Legend {
    tables: bool,
    keyed: bool,
    objects: bool,
    prefixes: bool,
    verbatim: bool,
}

impl Legend {
    fn merge(&mut self, other: Legend) {
        self.tables |= other.tables;
        self.keyed |= other.keyed;
        self.objects |= other.objects;
        self.prefixes |= other.prefixes;
        self.verbatim |= other.verbatim;
    }

    fn text(self) -> String {
        let mut out = String::new();
        if self.tables {
            out.push_str(" Tables: each row gives the \"# rows\" cells, then key=value where it differs from \"# default\"; ~ = key absent.");
        }
        if self.keyed {
            out.push_str(" Column * = the member key.");
        }
        if self.objects {
            out.push_str(" a.b = key b inside object a.");
        }
        if self.prefixes {
            out.push_str(" \"# prefix\" columns omit that prefix.");
        }
        if self.verbatim {
            out.push_str(" A row \"= …\" is an item kept as is.");
        }
        out
    }
}

/// Vue compacte d'un document JSON complet (ou d'au moins trois lignes JSON), ou `None` si
/// l'entrée n'en est pas un, si elle a des clés dupliquées, ou si la vue ne se décode pas
/// exactement en la même valeur.
pub fn encode(raw: &str) -> Option<String> {
    if raw.len() > MAX_INPUT_BYTES {
        return None;
    }
    let (value, source) = match serde_json::from_str::<Value>(raw) {
        Ok(value) if !has_duplicate_keys(raw) => (value, "the JSON output".to_string()),
        Ok(_) => return None,
        Err(_) => {
            let lines = json_lines(raw)?;
            let source = format!("the {} JSON lines", lines.len());
            (Value::Array(lines), source)
        }
    };
    if !is_nonempty_container(&value) || !numbers_keep_lexemes(raw, &value) {
        return None;
    }
    let mut legend = Legend::default();
    let body = block(&value, 0, &mut legend);
    let view = format!(
        "{HEADER_PREFIX}: same data as {source} ({} bytes), not its bytes; {RECOVERY_PREFIX}{}.{}]\n{body}",
        raw.len(),
        tee_id(raw.as_bytes()),
        legend.text(),
    );
    let decoded = decode(&view).ok()?;
    (serde_json::to_string(&decoded).ok()? == serde_json::to_string(&value).ok()?).then_some(view)
}

/// Une valeur JSON par ligne (journaux d'API, `docker … --format json`), sans ligne vide.
fn json_lines(raw: &str) -> Option<Vec<Value>> {
    let body = raw.strip_suffix('\n').unwrap_or(raw);
    let lines: Option<Vec<Value>> = body
        .split('\n')
        .map(|line| {
            let line = line.strip_suffix('\r').unwrap_or(line);
            if has_duplicate_keys(line) {
                return None;
            }
            serde_json::from_str(line).ok()
        })
        .collect();
    lines.filter(|lines| lines.len() >= MIN_TABLE_ROWS)
}

/// Début de l'en-tête dans une sortie : première ligne, ou deuxième après une ligne d'état
/// (`[FAIL] Command failed …`).
fn header_start(output: &str) -> Option<usize> {
    if output.starts_with(HEADER_PREFIX) {
        return Some(0);
    }
    let second = output.find('\n')? + 1;
    output[second..]
        .starts_with(HEADER_PREFIX)
        .then_some(second)
}

/// Position de l'identifiant `tee` dans l'en-tête.
fn recovery_id_range(output: &str) -> Option<std::ops::Range<usize>> {
    let line_start = header_start(output)?;
    let line_end = output[line_start..]
        .find('\n')
        .map_or(output.len(), |offset| line_start + offset);
    let start = output[line_start..line_end]
        .find(RECOVERY_PREFIX)
        .map(|offset| line_start + offset + RECOVERY_PREFIX.len())?;
    let end = output[start..line_end]
        .find('.')
        .map_or(line_end, |offset| start + offset);
    Some(start..end)
}

/// Vrai si `output` porte la vue que `encode` a écrite pour ce `raw` : l'en-tête désigne alors
/// exactement `tee_id(raw)`. Une sortie brute qui contient une ancienne vue (fichier relu,
/// journal) n'en est pas une et ne doit jamais être réécrite.
pub fn is_own_view(output: &str, raw: &str) -> bool {
    output != raw
        && recovery_id_range(output).is_some_and(|range| output[range] == tee_id(raw.as_bytes()))
}

/// Remplace l'identifiant `tee` de l'en-tête par celui que l'archive a réellement écrit (les
/// octets archivés peuvent différer du texte décodé, par exemple une capture UTF-16).
pub fn rebind_recovery(output: &mut String, id: &str) -> bool {
    let Some(range) = recovery_id_range(output) else {
        return false;
    };
    output.replace_range(range, id);
    true
}

// ---------------------------------------------------------------------------------------------
// Rendu

fn indent(depth: usize) -> String {
    INDENT.repeat(depth)
}

fn is_nonempty_container(value: &Value) -> bool {
    match value {
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
        _ => false,
    }
}

/// Bloc multiligne d'un conteneur non vide au niveau `depth` : la plus courte des formes
/// possibles (table, liste, membres), chacune terminée par un retour à la ligne.
fn block(value: &Value, depth: usize, legend: &mut Legend) -> String {
    let (plain, plain_legend) = match value {
        Value::Object(map) => {
            let mut used = Legend::default();
            (object_block(map, depth, &mut used), used)
        }
        Value::Array(items) => {
            let mut used = Legend::default();
            (list_block(items, depth, &mut used), used)
        }
        _ => unreachable!("block() reçoit un conteneur"),
    };
    // Une table à clés exige des objets partout ; un tableau garde ses autres éléments tels quels.
    let rows: Option<Vec<Row>> = match value {
        Value::Object(map) => map
            .iter()
            .map(|(key, value)| value.is_object().then_some((Some(key), value)))
            .collect(),
        Value::Array(items) => Some(items.iter().map(|item| (None, item)).collect()),
        _ => None,
    };
    let mut table_legend = Legend::default();
    match rows.and_then(|rows| table_block(&rows, depth, &mut table_legend)) {
        Some(table) if table.len() < plain.len() => {
            legend.merge(table_legend);
            table
        }
        _ => {
            legend.merge(plain_legend);
            plain
        }
    }
}

/// Valeur après `clé:` ou `-` : en ligne si c'est plus court, sinon en bloc au niveau suivant.
fn attach(value: &Value, depth: usize, legend: &mut Legend) -> String {
    let inline = value_token(value);
    if !is_nonempty_container(value) {
        return format!(" {inline}\n");
    }
    let mut child_legend = Legend::default();
    let child = block(value, depth + 1, &mut child_legend);
    if child.len() < inline.len() + 1 {
        legend.merge(child_legend);
        format!("\n{child}")
    } else {
        format!(" {inline}\n")
    }
}

fn object_block(map: &Map<String, Value>, depth: usize, legend: &mut Legend) -> String {
    let mut out = String::new();
    for (key, value) in map {
        out.push_str(&indent(depth));
        out.push_str(&key_token(key));
        out.push(':');
        out.push_str(&attach(value, depth, legend));
    }
    out
}

fn list_block(items: &[Value], depth: usize, legend: &mut Legend) -> String {
    let mut out = String::new();
    for item in items {
        out.push_str(&indent(depth));
        out.push('-');
        out.push_str(&attach(item, depth, legend));
    }
    out
}

/// Ordre commun des clés des objets d'une table, et pour chaque élément s'il y entre : un objet
/// dont les clés contredisent l'ordre déjà établi, ou un élément qui n'est pas un objet, reste
/// tel quel (`= …`) à sa place.
fn table_order<'a>(
    items: impl Iterator<Item = Option<&'a Map<String, Value>>>,
) -> (Vec<&'a str>, Vec<bool>) {
    let mut columns: Vec<&str> = Vec::new();
    let mut fits = Vec::new();
    for item in items {
        let Some(object) = item else {
            fits.push(false);
            continue;
        };
        match merged_keys(std::iter::once(object), columns.clone()) {
            Some(merged) => {
                columns = merged;
                fits.push(true);
            }
            None => fits.push(false),
        }
    }
    (columns, fits)
}

/// Ordre commun des clés d'objets, à partir de `columns` : chacun doit lister ses clés dans un
/// ordre compatible, sinon la table ne pourrait pas le restituer.
fn merged_keys<'a>(
    objects: impl Iterator<Item = &'a Map<String, Value>>,
    mut columns: Vec<&'a str>,
) -> Option<Vec<&'a str>> {
    for object in objects {
        let mut position = 0;
        for key in object.keys() {
            match columns.iter().position(|c| *c == key) {
                Some(found) if found >= position => position = found + 1,
                Some(_) => return None,
                None => {
                    columns.insert(position, key);
                    position += 1;
                }
            }
        }
    }
    Some(columns)
}

/// Partie de chemin d'une colonne aplatie : nue et sans point, pour que `a.b` reste univoque.
fn is_flat_part(key: &str) -> bool {
    is_bare(key, true) && !key.contains('.')
}

fn get_path<'a>(row: &'a Map<String, Value>, path: &[&str]) -> Option<&'a Value> {
    let (first, rest) = path.split_first()?;
    let mut value = row.get(*first)?;
    for part in rest {
        value = value.as_object()?.get(*part)?;
    }
    Some(value)
}

/// Colonnes d'une table, en aplatissant un objet présent et non vide dans toutes les lignes.
fn flatten<'a>(
    rows: &[&'a Map<String, Value>],
    keys: &[&'a str],
    parent: &[&'a str],
    columns: &mut Vec<Vec<&'a str>>,
    objects: &mut Vec<Vec<&'a str>>,
) {
    for key in keys {
        let mut path = parent.to_vec();
        path.push(key);
        let children: Option<Vec<&Map<String, Value>>> = rows
            .iter()
            .map(|row| get_path(row, &path)?.as_object().filter(|o| !o.is_empty()))
            .collect();
        let dotted = format!("{key}.");
        let sub_keys = children
            .filter(|_| {
                path.len() <= MAX_OBJECT_DEPTH
                    && is_flat_part(key)
                    && !keys.iter().any(|other| other.starts_with(&dotted))
            })
            .and_then(|children| merged_keys(children.into_iter(), Vec::new()))
            .filter(|sub| sub.iter().all(|k| is_flat_part(k)));
        match sub_keys {
            Some(sub) => {
                objects.push(path.clone());
                flatten(rows, &sub, &path, columns, objects);
            }
            None => columns.push(path),
        }
    }
}

enum Role {
    Every(String),
    Default(String),
    Positional,
}

fn column_token(path: &[&str]) -> String {
    if path == [KEY_COLUMN] {
        return KEY_COLUMN.to_string();
    }
    if path.len() == 1 {
        key_token(path[0])
    } else {
        path.join(".")
    }
}

/// Préfixe commun de chaînes (base d'URL, répertoire), coupé après un `/` pour que le reste
/// garde son sens : un horodatage ou un identifiant n'est jamais coupé en deux.
fn common_prefix(cells: &[Option<&Value>]) -> Option<String> {
    let mut texts = Vec::with_capacity(cells.len());
    for cell in cells {
        match cell {
            Some(Value::String(text)) => texts.push(text.as_str()),
            Some(_) => return None,
            None => {}
        }
    }
    if texts.len() < MIN_TABLE_ROWS {
        return None;
    }
    let first = texts[0];
    let mut end = first.len();
    for text in &texts[1..] {
        end = first
            .char_indices()
            .zip(text.chars())
            .take_while(|((_, a), b)| a == b)
            .last()
            .map_or(0, |((i, c), _)| i + c.len_utf8())
            .min(end);
    }
    let cut = first[..end].rfind('/')? + 1;
    (first[..cut].chars().count() >= MIN_PREFIX_CHARS).then(|| first[..cut].to_string())
}

/// Ligne de table : la clé de membre quand la table rend un objet, puis l'élément.
type Row<'a> = (Option<&'a String>, &'a Value);

/// Table d'objets ; `rows` porte la clé de membre quand la table rend un objet.
fn table_block(rows: &[Row], depth: usize, legend: &mut Legend) -> Option<String> {
    if rows.len() < MIN_TABLE_ROWS {
        return None;
    }
    let keyed = rows[0].0.is_some();
    let (keys, fits) = table_order(rows.iter().map(|(_, item)| item.as_object()));
    let objects_only: Vec<&Map<String, Value>> = rows
        .iter()
        .zip(&fits)
        .filter_map(|((_, item), fit)| item.as_object().filter(|_| *fit))
        .collect();
    // `*` désigne la colonne des clés de membre : une clé littérale `*` serait ambiguë. Une table
    // à clés ne garde aucun membre tel quel.
    if objects_only.len() < MIN_TABLE_ROWS
        || (keyed && objects_only.len() != rows.len())
        || keys.is_empty()
        || keys.contains(&KEY_COLUMN)
    {
        return None;
    }
    let mut columns: Vec<Vec<&str>> = Vec::new();
    let mut objects: Vec<Vec<&str>> = Vec::new();
    if keyed {
        columns.push(vec![KEY_COLUMN]);
    }
    flatten(&objects_only, &keys, &[], &mut columns, &mut objects);
    let key_cell = |row: &Row| -> String { row.0.map_or_else(String::new, |key| key_token(key)) };
    let cells_of = |path: &[&str]| -> Vec<Option<&Value>> {
        objects_only.iter().map(|row| get_path(row, path)).collect()
    };
    let mut roles = Vec::with_capacity(columns.len());
    let mut prefixes: Vec<Option<String>> = Vec::with_capacity(columns.len());
    for path in &columns {
        if path.as_slice() == [KEY_COLUMN] {
            roles.push(Role::Positional);
            prefixes.push(None);
            continue;
        }
        let values = cells_of(path);
        let cells: Vec<String> = values.iter().map(|v| cell_token(*v)).collect();
        let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        for cell in &cells {
            *counts.entry(cell.as_str()).or_default() += 1;
        }
        // Le plus fréquent ; à égalité, le premier rencontré dans les lignes (rendu déterministe).
        let mut mode = cells[0].as_str();
        for cell in &cells {
            if counts[cell.as_str()] > counts[mode] {
                mode = cell;
            }
        }
        let token = column_token(path);
        if counts[mode] == objects_only.len() && mode != "~" {
            roles.push(Role::Every(mode.to_string()));
            prefixes.push(None);
            continue;
        }
        let positional: usize = cells.iter().map(|c| c.len() + 1).sum();
        let as_default: usize = token.len()
            + mode.len()
            + 2
            + cells
                .iter()
                .filter(|c| c.as_str() != mode)
                .map(|c| token.len() + c.len() + 2)
                .sum::<usize>();
        if as_default < positional {
            roles.push(Role::Default(mode.to_string()));
            prefixes.push(None);
        } else {
            roles.push(Role::Positional);
            prefixes.push(common_prefix(&values));
        }
    }
    // Une ligne sans cellule serait vide : au moins une colonne reste positionnelle.
    if !roles.iter().any(|r| matches!(r, Role::Positional)) {
        let pick = roles
            .iter()
            .position(|r| matches!(r, Role::Default(_)))
            .unwrap_or(0);
        roles[pick] = Role::Positional;
    }
    let pad = indent(depth);
    let tokens: Vec<String> = columns.iter().map(|p| column_token(p)).collect();
    let mut out = format!("{pad}# columns: {}\n", tokens.join(" "));
    if !objects.is_empty() {
        legend.objects = true;
        out.push_str(&format!(
            "{pad}# objects: {}\n",
            objects
                .iter()
                .map(|p| p.join("."))
                .collect::<Vec<_>>()
                .join(" ")
        ));
    }
    let prefix_pairs: Vec<String> = tokens
        .iter()
        .zip(&prefixes)
        .filter_map(|(t, p)| {
            p.as_ref()
                .map(|p| format!("{t}={}", value_token(&Value::String(p.clone()))))
        })
        .collect();
    if !prefix_pairs.is_empty() {
        legend.prefixes = true;
        out.push_str(&format!("{pad}# prefix: {}\n", prefix_pairs.join(" ")));
    }
    let pairs = |want_every: bool| -> String {
        tokens
            .iter()
            .zip(&roles)
            .filter_map(|(t, r)| match (r, want_every) {
                (Role::Every(v), true) | (Role::Default(v), false) => Some(format!("{t}={v}")),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    let every = pairs(true);
    if !every.is_empty() {
        out.push_str(&format!("{pad}# every row: {every}\n"));
    }
    let defaults = pairs(false);
    if !defaults.is_empty() {
        out.push_str(&format!("{pad}# default: {defaults}\n"));
    }
    out.push_str(&format!(
        "{pad}# rows: {}\n",
        tokens
            .iter()
            .zip(&roles)
            .filter(|(_, r)| matches!(r, Role::Positional))
            .map(|(t, _)| t.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    ));
    for (row, fit) in rows.iter().zip(&fits) {
        let Some(object) = row.1.as_object().filter(|_| *fit) else {
            legend.verbatim = true;
            out.push_str(&format!("{pad}= {}\n", value_token(row.1)));
            continue;
        };
        let mut cells = Vec::new();
        let mut overrides = Vec::new();
        for ((path, role), (token, prefix)) in
            columns.iter().zip(&roles).zip(tokens.iter().zip(&prefixes))
        {
            let cell = if path.as_slice() == [KEY_COLUMN] {
                key_cell(row)
            } else {
                match (get_path(object, path), prefix) {
                    (Some(Value::String(text)), Some(prefix)) => {
                        value_token(&Value::String(text[prefix.len()..].to_string()))
                    }
                    (value, _) => cell_token(value),
                }
            };
            match role {
                Role::Positional => cells.push(cell),
                Role::Default(default) if *default != cell => {
                    overrides.push(format!("{token}={cell}"))
                }
                _ => {}
            }
        }
        cells.extend(overrides);
        out.push_str(&pad);
        out.push_str(&cells.join(" "));
        out.push('\n');
    }
    legend.tables = true;
    legend.keyed |= keyed;
    Some(out)
}

fn cell_token(value: Option<&Value>) -> String {
    value.map_or_else(|| "~".to_string(), value_token)
}

/// Texte qu'un lecteur pourrait prendre pour un nombre, valide en JSON ou non (`01`, `1.`, `2e5`).
fn looks_numeric(text: &str) -> bool {
    text.chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-'))
        && text.matches('.').count() <= 1
}

/// Chaîne écrite sans guillemets : elle ne peut se lire ni comme nombre, littéral, absence,
/// élément de liste, en-tête de table, ni contenir un séparateur de la grammaire.
fn is_bare(text: &str, key: bool) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    let first_ok = first.is_alphabetic()
        || matches!(first, '_' | '/' | '@' | '$')
        || (first == '.' && chars.clone().next().is_some_and(|c| !c.is_ascii_digit()))
        || (first.is_ascii_digit() && !looks_numeric(text));
    first_ok
        && chars.all(|c| {
            c.is_alphanumeric()
                || matches!(
                    c,
                    '_' | '.' | '/' | '@' | '+' | '-' | '$' | '%' | '^' | '*' | '!' | '?' | '&'
                )
                || (c == ':' && !key)
        })
        && !matches!(text, "true" | "false" | "null")
}

fn key_token(key: &str) -> String {
    if is_bare(key, true) {
        key.to_string()
    } else {
        Value::String(key.to_string()).to_string()
    }
}

fn value_token(value: &Value) -> String {
    match value {
        Value::String(text) if is_bare(text, false) => text.clone(),
        other => other.to_string(),
    }
}

// ---------------------------------------------------------------------------------------------
// Décodage

#[derive(Debug, Clone)]
enum Token {
    Value(Value),
    Absent,
}

fn split_token(text: &str) -> Result<(Token, &str), String> {
    let first = text.chars().next().ok_or("jeton attendu")?;
    if matches!(first, '"' | '{' | '[') {
        let mut stream = serde_json::Deserializer::from_str(text).into_iter::<Value>();
        let value = stream
            .next()
            .ok_or("valeur JSON attendue")?
            .map_err(|e| e.to_string())?;
        let end = stream.byte_offset();
        return Ok((Token::Value(value), &text[end..]));
    }
    let end = text.find(' ').unwrap_or(text.len());
    let (word, rest) = text.split_at(end);
    let token = match word {
        "~" => Token::Absent,
        "true" => Token::Value(Value::Bool(true)),
        "false" => Token::Value(Value::Bool(false)),
        "null" => Token::Value(Value::Null),
        _ if first.is_ascii_digit() || first == '-' => {
            match serde_json::from_str::<Value>(word) {
                // Le lexème relu doit s'écrire à l'identique : sinon ce n'est pas un nombre de la vue.
                Ok(number)
                    if number.is_number() && {
                        let printed = number.to_string();
                        printed == word
                    } =>
                {
                    Token::Value(number)
                }
                _ if is_bare(word, false) => Token::Value(Value::String(word.to_string())),
                _ => return Err(format!("nombre invalide : {word}")),
            }
        }
        _ if is_bare(word, false) => Token::Value(Value::String(word.to_string())),
        _ => return Err(format!("jeton invalide : {word}")),
    };
    Ok((token, rest))
}

fn split_key<'a>(text: &'a str, terminators: &[char]) -> Result<(String, &'a str), String> {
    if text.starts_with('"') {
        return match split_token(text)? {
            (Token::Value(Value::String(key)), rest) => Ok((key, rest)),
            _ => Err("clé attendue".into()),
        };
    }
    let end = text.find(terminators).unwrap_or(text.len());
    let key = &text[..end];
    if !is_bare(key, true) && key != KEY_COLUMN {
        return Err(format!("clé invalide : {key}"));
    }
    Ok((key.to_string(), &text[end..]))
}

fn value_of(token: Token) -> Result<Value, String> {
    match token {
        Token::Value(value) => Ok(value),
        Token::Absent => Err("~ hors d'une table".into()),
    }
}

/// Une valeur occupe tout le reste de la ligne.
fn whole_value(text: &str) -> Result<Value, String> {
    let (token, rest) = split_token(text)?;
    if !rest.is_empty() {
        return Err(format!("texte en trop : {rest}"));
    }
    value_of(token)
}

struct Lines<'a> {
    lines: Vec<&'a str>,
    next: usize,
}

impl<'a> Lines<'a> {
    /// Contenu de la ligne courante si elle est exactement au niveau `depth`.
    fn at(&self, depth: usize) -> Option<&'a str> {
        let line = *self.lines.get(self.next)?;
        let pad = depth * INDENT.len();
        let content = line.get(pad..)?;
        (line.as_bytes()[..pad].iter().all(|b| *b == b' ') && !content.starts_with(' '))
            .then_some(content)
    }
}

/// Lit une vue produite par `encode` et rend la valeur JSON qu'elle décrit (pour une suite de
/// lignes JSON : le tableau de ces lignes).
pub fn decode(view: &str) -> Result<Value, String> {
    let (header, body) = view.split_once('\n').ok_or("en-tête absent")?;
    if !header.starts_with(HEADER_PREFIX) || !header.ends_with(']') {
        return Err("en-tête inconnu".into());
    }
    let mut lines = Lines {
        lines: body.lines().collect(),
        next: 0,
    };
    let value = read_block(&mut lines, 0)?;
    if lines.next != lines.lines.len() {
        return Err(format!("ligne inattendue : {}", lines.lines[lines.next]));
    }
    Ok(value)
}

fn read_block(lines: &mut Lines, depth: usize) -> Result<Value, String> {
    let first = lines.at(depth).ok_or("bloc vide")?;
    if first.starts_with("# columns: ") {
        read_table(lines, depth)
    } else if first == "-" || first.starts_with("- ") {
        let mut items = Vec::new();
        while let Some(line) = lines.at(depth) {
            let rest = match line.strip_prefix('-') {
                Some(rest) if rest.is_empty() || rest.starts_with(' ') => rest,
                _ => break,
            };
            lines.next += 1;
            items.push(read_attached(lines, depth, rest)?);
        }
        Ok(Value::Array(items))
    } else {
        let mut map = Map::new();
        while let Some(line) = lines.at(depth) {
            if line.starts_with('-') || line.starts_with('#') {
                break;
            }
            let (key, rest) = split_key(line, &[':'])?;
            let rest = rest.strip_prefix(':').ok_or("`:` attendu après la clé")?;
            lines.next += 1;
            let value = read_attached(lines, depth, rest)?;
            if map.insert(key, value).is_some() {
                return Err("clé répétée".into());
            }
        }
        Ok(Value::Object(map))
    }
}

/// Valeur qui suit `clé:` ou `-` : en ligne après une espace, sinon bloc au niveau suivant.
fn read_attached(lines: &mut Lines, depth: usize, rest: &str) -> Result<Value, String> {
    match rest.strip_prefix(' ') {
        Some(inline) => whole_value(inline),
        None if rest.is_empty() => read_block(lines, depth + 1),
        None => Err(format!("séparateur attendu : {rest}")),
    }
}

fn read_keys(text: &str) -> Result<Vec<String>, String> {
    let mut keys = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let (key, after) = split_key(rest, &[' '])?;
        keys.push(key);
        rest = after.strip_prefix(' ').unwrap_or(after);
    }
    Ok(keys)
}

fn read_pairs(text: &str) -> Result<Vec<(String, Token)>, String> {
    let mut pairs = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let (key, after) = split_key(rest, &['=', ' '])?;
        let after = after.strip_prefix('=').ok_or("`=` attendu")?;
        let (token, after) = split_token(after)?;
        pairs.push((key, token));
        rest = after.strip_prefix(' ').unwrap_or(after);
    }
    Ok(pairs)
}

/// Chemin d'une colonne : `a.b` se lit `b` dans l'objet `a` seulement si `a` est déclaré.
fn column_path(token: &str, objects: &[String]) -> Vec<String> {
    let parent = objects
        .iter()
        .filter(|o| {
            token.len() > o.len() + 1
                && token.starts_with(o.as_str())
                && token.as_bytes()[o.len()] == b'.'
        })
        .max_by_key(|o| o.len());
    match parent {
        Some(parent) => {
            let mut path: Vec<String> = parent.split('.').map(str::to_string).collect();
            path.push(token[parent.len() + 1..].to_string());
            path
        }
        None => vec![token.to_string()],
    }
}

fn insert_path(row: &mut Map<String, Value>, path: &[String], value: Value) -> Result<(), String> {
    let (last, parents) = path.split_last().ok_or("chemin vide")?;
    let mut map = row;
    for part in parents {
        map = map
            .entry(part.clone())
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or("objet attendu")?;
    }
    if map.insert(last.clone(), value).is_some() {
        return Err("cellule répétée".into());
    }
    Ok(())
}

fn read_table(lines: &mut Lines, depth: usize) -> Result<Value, String> {
    let header = |lines: &mut Lines, label: &str| -> Option<String> {
        let rest = lines.at(depth)?.strip_prefix(label)?.to_string();
        lines.next += 1;
        Some(rest)
    };
    let columns = read_keys(&header(lines, "# columns: ").ok_or("# columns attendu")?)?;
    let objects = match header(lines, "# objects: ") {
        Some(text) => text.split(' ').map(str::to_string).collect(),
        None => Vec::new(),
    };
    let prefixes = match header(lines, "# prefix: ") {
        Some(text) => read_pairs(&text)?,
        None => Vec::new(),
    };
    let every = match header(lines, "# every row: ") {
        Some(text) => read_pairs(&text)?,
        None => Vec::new(),
    };
    let defaults = match header(lines, "# default: ") {
        Some(text) => read_pairs(&text)?,
        None => Vec::new(),
    };
    let positional = read_keys(&header(lines, "# rows: ").ok_or("# rows attendu")?)?;
    let keyed = columns.first().map(String::as_str) == Some(KEY_COLUMN);
    for key in every
        .iter()
        .chain(&defaults)
        .chain(&prefixes)
        .map(|(k, _)| k)
        .chain(&positional)
    {
        if !columns.contains(key) {
            return Err(format!("colonne inconnue : {key}"));
        }
    }
    let lookup = |pairs: &[(String, Token)], column: &str| -> Option<Token> {
        pairs
            .iter()
            .find(|(k, _)| k == column)
            .map(|(_, t)| t.clone())
    };
    let paths: Vec<Vec<String>> = columns.iter().map(|c| column_path(c, &objects)).collect();
    let mut rows = Vec::new();
    let mut members = Map::new();
    while let Some(line) = lines.at(depth) {
        if line.starts_with('#') {
            return Err("en-tête de table inattendu".into());
        }
        lines.next += 1;
        if let Some(item) = line.strip_prefix("= ") {
            if keyed {
                return Err("élément tel quel dans une table à clés".into());
            }
            rows.push(whole_value(item)?);
            continue;
        }
        let mut rest = line;
        let mut member_key = None;
        let mut cells = Vec::with_capacity(positional.len());
        for column in &positional {
            if column == KEY_COLUMN {
                let (key, after) = split_key(rest, &[' '])?;
                member_key = Some(key);
                rest = after.strip_prefix(' ').unwrap_or(after);
                continue;
            }
            let (token, after) = split_token(rest)?;
            cells.push(token);
            rest = after.strip_prefix(' ').unwrap_or(after);
        }
        let overrides = read_pairs(rest)?;
        for (key, _) in &overrides {
            if lookup(&defaults, key).is_none() {
                return Err(format!("écart sans défaut : {key}"));
            }
        }
        let mut cells = cells.into_iter();
        let mut row = Map::new();
        for (column, path) in columns.iter().zip(&paths) {
            if column == KEY_COLUMN {
                continue;
            }
            let token = if let Some(token) = lookup(&every, column) {
                Some(token)
            } else if positional.contains(column) {
                let token = cells.next();
                match (token, lookup(&prefixes, column)) {
                    (
                        Some(Token::Value(Value::String(text))),
                        Some(Token::Value(Value::String(prefix))),
                    ) => Some(Token::Value(Value::String(prefix + &text))),
                    (Some(Token::Absent), Some(_)) => Some(Token::Absent),
                    (Some(_), Some(_)) => {
                        return Err(format!("cellule préfixée non textuelle : {column}"))
                    }
                    (token, _) => token,
                }
            } else {
                lookup(&overrides, column).or_else(|| lookup(&defaults, column))
            };
            match token {
                Some(Token::Value(value)) => insert_path(&mut row, path, value)?,
                Some(Token::Absent) => {}
                None => return Err(format!("colonne sans valeur : {column}")),
            }
        }
        if keyed {
            let key = member_key.ok_or("clé de membre absente")?;
            if members.insert(key, Value::Object(row)).is_some() {
                return Err("clé de membre répétée".into());
            }
        } else {
            rows.push(Value::Object(row));
        }
    }
    if keyed {
        if members.is_empty() {
            return Err("table sans ligne".into());
        }
        return Ok(Value::Object(members));
    }
    if rows.is_empty() {
        return Err("table sans ligne".into());
    }
    Ok(Value::Array(rows))
}

// ---------------------------------------------------------------------------------------------
// Lexèmes numériques : même avec `arbitrary_precision`, l'analyse écrit `-0` en `0` et `1E3` en
// `1e+3`. La valeur analysée ne le montre pas ; seul le texte brut le peut.

/// Vrai si chaque nombre du texte brut, dans l'ordre du document, s'écrit encore de la même
/// façon dans `value` (qui doit provenir de ce texte).
pub(crate) fn numbers_keep_lexemes(raw: &str, value: &Value) -> bool {
    let mut lexemes = Vec::new();
    let mut chars = raw.char_indices().peekable();
    while let Some((start, c)) = chars.next() {
        if c == '"' {
            let mut escaped = false;
            for (_, c) in chars.by_ref() {
                match (escaped, c) {
                    (true, _) => escaped = false,
                    (false, '\\') => escaped = true,
                    (false, '"') => break,
                    _ => {}
                }
            }
        } else if c == '-' || c.is_ascii_digit() {
            let mut end = start + 1;
            while let Some(&(i, c)) = chars.peek() {
                if !(c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-')) {
                    break;
                }
                end = i + 1;
                chars.next();
            }
            lexemes.push(&raw[start..end]);
        }
    }
    fn walk(value: &Value, out: &mut Vec<String>) {
        match value {
            Value::Number(number) => out.push(number.to_string()),
            Value::Array(items) => items.iter().for_each(|item| walk(item, out)),
            Value::Object(map) => map.values().for_each(|item| walk(item, out)),
            _ => {}
        }
    }
    let mut rendered = Vec::new();
    walk(value, &mut rendered);
    rendered.len() == lexemes.len() && rendered.iter().zip(&lexemes).all(|(a, b)| a == b)
}

// ---------------------------------------------------------------------------------------------
// Clés dupliquées : `serde_json::Value` garde la dernière et efface les autres sans le dire.

pub(crate) fn has_duplicate_keys(raw: &str) -> bool {
    use serde::de::{DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
    struct Unique;
    impl<'de> DeserializeSeed<'de> for Unique {
        type Value = ();
        fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
            d.deserialize_any(Unique)
        }
    }
    impl<'de> Visitor<'de> for Unique {
        type Value = ();
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("JSON")
        }
        fn visit_bool<E>(self, _: bool) -> Result<(), E> {
            Ok(())
        }
        fn visit_i64<E>(self, _: i64) -> Result<(), E> {
            Ok(())
        }
        fn visit_u64<E>(self, _: u64) -> Result<(), E> {
            Ok(())
        }
        fn visit_f64<E>(self, _: f64) -> Result<(), E> {
            Ok(())
        }
        fn visit_str<E>(self, _: &str) -> Result<(), E> {
            Ok(())
        }
        fn visit_unit<E>(self) -> Result<(), E> {
            Ok(())
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
            while seq.next_element_seed(Unique)?.is_some() {}
            Ok(())
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
            let mut seen = std::collections::HashSet::new();
            while let Some(key) = map.next_key::<String>()? {
                if !seen.insert(key) {
                    return Err(serde::de::Error::custom("duplicate key"));
                }
                map.next_value_seed(Unique)?;
            }
            Ok(())
        }
    }
    let mut deserializer = serde_json::Deserializer::from_str(raw);
    Unique.deserialize(&mut deserializer).is_err()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Restauration exacte de la valeur, ordre des clés compris : la comparaison porte sur le
    /// texte sérialisé, car l'égalité de `Map` ignore l'ordre.
    fn assert_restores(raw: &str) -> String {
        let view = encode(raw).unwrap_or_else(|| panic!("aucune vue pour {raw}"));
        let decoded = decode(&view).unwrap();
        let expected: Value =
            serde_json::from_str(raw).unwrap_or_else(|_| Value::Array(json_lines(raw).unwrap()));
        assert_eq!(
            serde_json::to_string(&decoded).unwrap(),
            serde_json::to_string(&expected).unwrap(),
            "{view}"
        );
        view
    }

    fn fixture(path: &str) -> String {
        std::fs::read_to_string(format!("{}/{path}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    #[test]
    fn corpus_tables_restore_bytes_and_keep_every_probe() {
        let manifest: Value =
            serde_json::from_str(&fixture("bench/headroom-2026-10-19/corpus/manifest.json"))
                .unwrap();
        for case in manifest.as_array().unwrap() {
            let id = case["id"].as_str().unwrap();
            if !id.starts_with("json-") {
                continue;
            }
            let raw = fixture(&format!("bench/headroom-2026-10-19/corpus/{id}.txt"));
            let view = assert_restores(&raw);
            // Les deux tableaux sont écrits avec un retrait de deux espaces : la vue redonne
            // même les octets, sans passer par l'archive.
            let pretty = serde_json::to_string_pretty(&decode(&view).unwrap()).unwrap();
            assert_eq!(pretty, raw.trim_end_matches('\n'));
            for probe in case["probes"].as_array().unwrap() {
                assert!(view.contains(probe.as_str().unwrap()), "{id}: {probe}");
            }
            assert!(view.contains(&format!(
                "exact original: lm-resizer tee read {}.",
                &case["sha256"].as_str().unwrap()[..12]
            )));
        }
    }

    #[test]
    fn real_outputs_restore_and_keep_their_facts() {
        let cases: [(&str, &[&str]); 7] = [
            (
                "cargo-metadata.json",
                &[
                    "name: lm-resizer",
                    "version: 0.2.6",
                    "serde_json \"^1\" [\"preserve_order\",\"arbitrary_precision\",\"raw_value\"]",
                    "proptest \"^1\" [] kind=dev",
                    "target=\"cfg(unix)\"",
                ],
            ),
            (
                "ollama-tags.json",
                &[
                    "llama3.1:8b",
                    "# objects: details",
                    "details.format=gguf",
                    "22285832047",
                ],
            ),
            (
                "github-tree.json",
                &[
                    "# prefix: url=https://api.github.com/repos/serde-rs/json/git/",
                    "src/lib.rs",
                    "truncated: false",
                ],
            ),
            (
                "docker-image-inspect.json",
                &["postgres:15-alpine", "redis:7-alpine", "PG_MAJOR=15"],
            ),
            ("npm-ls.json", &["@colbymchenry/codegraph", "1.6.2"]),
            (
                "rg-json.ndjson",
                &[
                    "same data as the 104 JSON lines",
                    "type=begin",
                    "= {\"data\":{\"elapsed_total\"",
                    "1445 52894",
                ],
            ),
            (
                "ollama-generate.ndjson",
                &[
                    "same data as the 21 JSON lines",
                    "done=true",
                    "done_reason=stop",
                    "\" prime\"",
                ],
            ),
        ];
        for (file, facts) in cases {
            let raw = fixture(&format!("fixtures/json-real/{file}"));
            let view = assert_restores(&raw);
            for fact in facts {
                assert!(view.contains(fact), "{file}: {fact}\n{view}");
            }
        }
    }

    const TRICKY_STRINGS: &[&str] = &[
        "",
        "true",
        "false",
        "null",
        "42",
        "-1",
        "1.0",
        "1e5",
        "1E+5",
        "01",
        "1.",
        "e5",
        "~",
        "*",
        "#x",
        "-x",
        "- x",
        "a=b",
        "a b",
        " lead",
        "trail ",
        "quote\"inside",
        "back\\slash",
        "new\nline",
        "cr\rlf",
        "tab\t",
        "é",
        "日本語",
        "emoji 🚀",
        "zwj\u{200d}j",
        "nbsp\u{a0}",
        "sep\u{2028}",
        "bom\u{feff}",
        "mixed: colon",
        "key:like",
        "1.0.3",
        "2026-10-18",
        "2026-10-18T15:33:05Z",
        "26e15783a1c6",
        "0x1F",
        ".5",
        ".github",
        "..",
        "/",
        "@scope/pkg",
        "$HOME",
        "% 50",
        "^1.2",
        "# columns: a",
        "= x",
        "[lm-resizer compact JSON v1: x; exact original: lm-resizer tee read 000000000000.]",
        "\u{0}nul",
        "\u{1b}[31m",
        "a\u{301}",
    ];

    #[test]
    fn tricky_strings_survive_as_values_keys_cells_defaults_and_prefixes() {
        for text in TRICKY_STRINGS {
            // Valeur et clé de membre.
            assert_restores(&json!({ "v": text, *text: 1, "pad": [1, 2, 3] }).to_string());
            // Cellule positionnelle, défaut, écart au défaut, valeur commune, clé de table à clés.
            let rows: Vec<Value> = (0..6)
                .map(|i| {
                    json!({ "id": format!("row-{i}"), "pos": format!("{text}{i}"),
                    "dflt": if i == 3 { json!(text) } else { json!("same") },
                    "every": text, "odd": if i % 2 == 0 { json!(text) } else { json!(null) } })
                })
                .collect();
            assert_restores(&serde_json::to_string_pretty(&rows).unwrap());
            let keyed: Map<String, Value> = (0..4)
                .map(|i| (format!("{text}{i}"), json!({ "n": i, "s": text })))
                .collect();
            assert_restores(&Value::Object(keyed).to_string());
            let prefixed: Vec<Value> = (0..4)
                .map(|i| json!({ "url": format!("https://example.invalid/api/v1/{text}{i}") }))
                .collect();
            assert_restores(&Value::Array(prefixed).to_string());
        }
    }

    #[test]
    fn numbers_keep_their_exact_lexemes_or_the_view_is_refused() {
        let table = |n: &str| {
            format!("[{{\"n\":{n},\"k\":1}},{{\"n\":{n},\"k\":2}},{{\"n\":7,\"k\":{n}}}]")
        };
        for lexeme in [
            "0",
            "-0.0",
            "1.0",
            "1.50",
            "1e+3",
            "-1.5e-7",
            "12345678901234567890123",
            "-98765432109876543210",
            "0.1000000000000000055511151231257827",
            "1e-400",
        ] {
            let view = assert_restores(&table(lexeme));
            assert!(view.contains(lexeme), "{lexeme}: {view}");
            assert_restores(&format!("{{\"a\":{lexeme},\"b\":[{lexeme},\"{lexeme}\"]}}"));
        }
        // L'analyse réécrirait ces lexèmes : aucune vue réécrite, la suppression des blancs les
        // garde tels quels.
        for lexeme in ["-0", "1e3", "1E+3", "1e400", "4.0E-0", "-0e0"] {
            let raw = table(lexeme);
            assert!(encode(&raw).is_none(), "{lexeme}");
            assert!(
                crate::structured_views::json_view(&raw)
                    .is_none_or(|(name, view)| name == "json-compact" && view.contains(lexeme)),
                "{lexeme}"
            );
        }
        assert!(numbers_keep_lexemes(
            r#"{"s":"-0 1E3 \" 7","n":[1,-2.5]}"#,
            &json!({"s":"-0 1E3 \" 7","n":[1,-2.5]})
        ));
    }

    #[test]
    fn null_and_absent_keys_stay_distinct() {
        let raw = r#"[{"a":1,"b":null},{"a":2},{"a":3,"b":null},{"b":4},{"a":5,"b":null,"c":{}}]"#;
        let view = assert_restores(raw);
        assert!(view.contains('~'), "{view}");
        let decoded = decode(&view).unwrap();
        assert!(decoded[1].get("b").is_none());
        assert_eq!(decoded[0]["b"], Value::Null);
        assert!(decoded[3].get("a").is_none());
    }

    #[test]
    fn heterogeneous_and_conflicting_shapes_keep_order_and_types() {
        for raw in [
            r#"[1,"a",{"x":1},[2,[3]],null,{},[],true,-2.5e+3]"#,
            r#"[{"a":1,"b":2},{"b":3,"a":4},{"a":5,"b":6},{"a":7,"b":8}]"#,
            r#"[{"a":{"x":1}},{"a":[1]},{"a":"s"},{"a":null},{"a":{}}]"#,
            r#"{"deep":{"er":{"est":[{"k":[{"z":1},{"z":2},{"z":3}]},{"k":[]},{"k":{}}]}}}"#,
            r#"[{"d":{"x":1,"y":2}},{"d":{"y":3,"x":4}},{"d":{"x":5}}]"#,
            r#"[{"d":{"x":1},"d.x":2},{"d":{"x":3},"d.x":4},{"d":{"x":5},"d.x":6}]"#,
            r#"[{"d":{"e":{"f":{"g":{"h":1}}}}},{"d":{"e":{"f":{"g":{"h":2}}}}},{"d":{"e":{"f":{"g":{"h":3}}}}}]"#,
            r#"{"*":{"v":1},"x":{"v":2},"y":{"v":3}}"#,
            r#"[{"*":1},{"*":2},{"*":3}]"#,
            r#"{"a":{"v":1},"b":{"v":2},"c":{}}"#,
            "[[1,2],[3,4],[5,6],[7,8]]",
        ] {
            assert_restores(raw);
        }
    }

    #[test]
    fn odd_items_stay_in_place_inside_a_table() {
        let raw =
            r#"[{"a":1,"b":2},{"a":3,"b":4},5,{"b":6,"a":7},{"a":8,"b":9},"x",{"a":10},null,[1]]"#;
        let view = assert_restores(raw);
        for line in ["= 5", r#"= {"b":6,"a":7}"#, "= x", "= null", "= [1]"] {
            assert!(view.lines().any(|l| l == line), "{line}\n{view}");
        }
        assert!(view.contains("A row \"= …\" is an item kept as is."));
        // Une table à clés ne garde aucun membre tel quel : ici, des membres ordinaires.
        let view = assert_restores(r#"{"a":{"v":1},"b":{"v":2},"c":{"v":3},"d":5}"#);
        assert!(!view.contains("= "), "{view}");
    }

    #[test]
    fn duplicate_keys_and_partial_documents_are_refused() {
        assert!(encode(r#"[{"a":1,"a":2},{"a":3},{"a":4}]"#).is_none());
        assert!(encode("{\"a\":1}\n{\"a\":2,\"a\":3}\n{\"a\":4}\n").is_none());
        assert!(encode("{\"a\":1}\n\n{\"a\":2}\n{\"a\":3}\n").is_none());
        assert!(encode("{\"a\":1}\n{\"a\":2}\n").is_none());
        assert!(encode("[]").is_none());
        assert!(encode("\"text\"").is_none());
        assert!(encode("INFO service started").is_none());
    }

    #[test]
    fn recovery_id_is_rebound_after_a_status_line() {
        let raw = serde_json::to_string(&vec![json!({"k": "v", "n": 1}); 30]).unwrap();
        let mut output = format!(
            "[FAIL] Command failed (exit code: 2)\n{}",
            encode(&raw).unwrap()
        );
        assert!(is_own_view(&output, &raw));
        assert!(rebind_recovery(&mut output, "0123456789ab"));
        assert!(output.contains("exact original: lm-resizer tee read 0123456789ab."));
        assert!(!is_own_view(
            "plain text\nmore\n[lm-resizer compact JSON v1",
            "x"
        ));
    }

    #[test]
    fn a_saved_view_read_back_is_not_ours() {
        // Contre-revue du 19/10 : une sortie brute qui contient une ancienne vue (relue par `cat`,
        // copiée dans un journal) ne doit jamais voir son identifiant réécrit.
        let raw = serde_json::to_string(&vec![json!({"k": "v", "n": 1}); 30]).unwrap();
        let saved = encode(&raw).unwrap();
        assert!(!is_own_view(&saved, &saved));
        assert!(!is_own_view(&format!("{saved}trailing log line\n"), &saved));
        assert!(!is_own_view(&saved, &(raw.clone() + " ")));
    }

    #[test]
    fn decoder_rejects_malformed_views() {
        let header = format!("{HEADER_PREFIX}: test]\n");
        for body in [
            "# columns: a\n# rows: a\n",
            "# columns: a\n# rows: b\n1\n",
            "# columns: a b\n# default: b=1\n# rows: a\n1 c=2\n",
            "a: 1\na: 2\n",
            "a: 01\n",
            "a: -x\n",
            "- 1\nb: 2\n",
            "a:\n",
            "# columns: * v\n# rows: * v\nk 1\n= 2\n",
        ] {
            assert!(decode(&format!("{header}{body}")).is_err(), "{body}");
        }
        assert!(decode("no header\na: 1\n").is_err());
    }

    mod properties {
        use super::*;
        use proptest::prelude::*;

        fn number() -> impl Strategy<Value = Value> {
            "-?(0|[1-9][0-9]{0,24})(\\.[0-9]{1,18})?([eE][+-]?[0-9]{1,3})?"
                .prop_map(|lexeme| serde_json::from_str(&lexeme).unwrap())
        }

        fn text() -> impl Strategy<Value = String> {
            prop_oneof![
                3 => proptest::sample::select(TRICKY_STRINGS).prop_map(str::to_string),
                2 => "[a-z]{1,8}",
                1 => any::<String>(),
            ]
        }

        fn key() -> impl Strategy<Value = String> {
            prop_oneof![
                4 => proptest::sample::select(&["id", "name", "status", "d", "d.x", "x y", "*", "1", "é"][..])
                    .prop_map(str::to_string),
                1 => text(),
            ]
        }

        fn leaf() -> impl Strategy<Value = Value> {
            prop_oneof![
                Just(Value::Null),
                any::<bool>().prop_map(Value::Bool),
                number(),
                text().prop_map(Value::String),
                proptest::sample::select(&["ok", "failed", "eu-west"][..]).prop_map(|s| json!(s)),
                // Base commune longue : exerce `# prefix`, reste vide compris.
                "https://example\\.invalid/api/v1/[a-z0-9 ]{0,6}".prop_map(Value::String),
            ]
        }

        fn value() -> impl Strategy<Value = Value> {
            leaf().prop_recursive(4, 48, 8, |inner| {
                prop_oneof![
                    prop::collection::vec(inner.clone(), 0..8).prop_map(Value::Array),
                    prop::collection::vec((key(), inner), 0..6)
                        .prop_map(|pairs| Value::Object(pairs.into_iter().collect())),
                ]
            })
        }

        /// Tableaux d'objets proches, pour exercer colonnes, défauts, absences et aplatissement.
        fn table() -> impl Strategy<Value = Value> {
            let cell = prop_oneof![leaf(), value()];
            prop::collection::vec(
                prop::collection::vec((key(), proptest::option::of(cell)), 1..6),
                3..12,
            )
            .prop_map(|rows| {
                Value::Array(
                    rows.into_iter()
                        .map(|pairs| {
                            Value::Object(
                                pairs
                                    .into_iter()
                                    .filter_map(|(k, v)| Some((k, v?)))
                                    .collect(),
                            )
                        })
                        .collect(),
                )
            })
        }

        /// Colonne d'URL de même base, parfois absente : la forme `# prefix` à coup sûr.
        fn prefixed_table() -> impl Strategy<Value = Value> {
            prop::collection::vec(
                (
                    text(),
                    proptest::option::of("https://example\\.invalid/api/v1/[a-z0-9 /]{0,6}"),
                    leaf(),
                ),
                3..10,
            )
            .prop_map(|rows| {
                Value::Array(
                    rows.into_iter()
                        .map(|(id, url, other)| {
                            let mut row = Map::new();
                            row.insert("id".into(), Value::String(id));
                            if let Some(url) = url {
                                row.insert("url".into(), Value::String(url));
                            }
                            row.insert("other".into(), other);
                            Value::Object(row)
                        })
                        .collect(),
                )
            })
        }

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(512))]

            #[test]
            fn compact_then_restore_gives_the_original(value in prop_oneof![value(), table(), prefixed_table()]) {
                prop_assume!(is_nonempty_container(&value));
                let raw = serde_json::to_string_pretty(&value).unwrap();
                // Toute entrée valide sans clé dupliquée a une vue : un refus signalerait un
                // encodeur qui écrit ce que son décodeur relit autrement.
                let view = encode(&raw).expect("vue refusée par l'auto-vérification");
                let restored = serde_json::to_string_pretty(&decode(&view).unwrap()).unwrap();
                prop_assert_eq!(restored, raw);
            }

            #[test]
            fn json_lines_restore_line_by_line(lines in prop::collection::vec(value(), 3..10)) {
                let raw: String = lines.iter().map(|line| line.to_string() + "\n").collect();
                let view = encode(&raw).expect("vue refusée");
                prop_assert_eq!(decode(&view).unwrap(), Value::Array(lines));
            }

            #[test]
            fn chosen_json_view_is_never_longer(value in prop_oneof![value(), table()]) {
                for raw in [serde_json::to_string_pretty(&value).unwrap(), value.to_string()] {
                    if let Some((_, view)) = crate::structured_views::lossless_json(&raw) {
                        prop_assert!(view.len() < raw.len());
                        let counts = crate::token_metrics::TokenCounts::measure(&raw, &view);
                        prop_assert!(counts.compressed_tokens < counts.original_tokens);
                    }
                }
            }
        }
    }
}

//! SQL 只读守卫：词法级拒绝写语句、多语句与参数占位符。
//!
//! 守卫不解析完整 SQL 语义，只做客户端防误写；服务端仍应使用只读账号。

use serde_json::json;

use cosmic_common::CosmicError;

/// 守卫通过后的结果。
#[derive(Debug, Clone)]
pub struct GuardReport {
    /// 归一化后的首个有效关键字（`SELECT`/`WITH`）。
    pub normalized_first_keyword: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TokenKind {
    Word,
    Semicolon,
    Placeholder,
    Star,
    Dot,
    Comma,
    Literal,
}

#[derive(Debug, Clone)]
struct Token {
    text: String,
    position: usize,
    kind: TokenKind,
}

/// 校验 SQL 是否只读。
///
/// 通过返回首个关键字；拒绝返回 `SQL_REJECTED` 或
/// `SQL_PLACEHOLDER_NOT_SUPPORTED`。
pub fn guard_read_only(sql_text: &str) -> Result<GuardReport, CosmicError> {
    let sql_text = sql_text.strip_prefix('\u{FEFF}').unwrap_or(sql_text);
    if sql_text.trim().is_empty() {
        return Err(CosmicError::new("SQL_EMPTY", "SQL 文本为空"));
    }
    let tokens = lex(sql_text)?;

    if let Some(token) = tokens
        .iter()
        .find(|token| token.kind == TokenKind::Placeholder)
    {
        return Err(CosmicError::new(
            "SQL_PLACEHOLDER_NOT_SUPPORTED",
            "SQL parameter placeholders (?) are not supported.",
        )
        .with_details(json!({
            "reason": "PLACEHOLDER",
            "keyword": "?",
            "position": token.position,
        }))
        .with_hint("Inline a validated literal instead of using bound parameters."));
    }

    for (index, token) in tokens.iter().enumerate() {
        if token.kind != TokenKind::Semicolon {
            continue;
        }
        if tokens[index + 1..]
            .iter()
            .any(|next| next.kind != TokenKind::Semicolon)
        {
            return Err(rejected(
                "MULTI_STATEMENT",
                ";",
                token.position,
                "Only a single SELECT statement is allowed.",
            ));
        }
        if tokens[index + 1..]
            .iter()
            .any(|next| next.kind == TokenKind::Semicolon)
        {
            return Err(rejected(
                "MULTI_STATEMENT",
                ";",
                token.position,
                "Only a single SELECT statement is allowed.",
            ));
        }
    }

    let words: Vec<&Token> = tokens
        .iter()
        .filter(|token| token.kind == TokenKind::Word)
        .collect();
    let Some(first) = words.first() else {
        return Err(CosmicError::new("SQL_EMPTY", "SQL 文本没有有效语句"));
    };
    let first_keyword = first.text.to_ascii_uppercase();
    if !matches!(first_keyword.as_str(), "SELECT" | "WITH") {
        if let Some((reason, keyword)) = classify_keyword(&first_keyword) {
            return Err(rejected(
                reason,
                keyword,
                first.position,
                "Only SELECT statements are allowed.",
            ));
        }
        return Err(rejected(
            "NON_SELECT_KEYWORD",
            &first.text,
            first.position,
            "Only SELECT statements are allowed.",
        ));
    }

    for (index, word) in words.iter().enumerate() {
        let keyword = word.text.to_ascii_uppercase();
        if let Some((reason, keyword)) = classify_in_statement(&keyword) {
            return Err(rejected(
                reason,
                keyword,
                word.position,
                "Only SELECT statements are allowed.",
            ));
        }
        if keyword.starts_with("SP_") || keyword.starts_with("XP_") {
            return Err(rejected(
                "PROCEDURE_CALL",
                &word.text,
                word.position,
                "Stored procedure calls are not allowed.",
            ));
        }
        if keyword == "FOR"
            && let Some(next) = words.get(index + 1)
        {
            let next = next.text.to_ascii_uppercase();
            if next == "UPDATE" || next == "SHARE" {
                return Err(rejected(
                    "LOCK_CLAUSE",
                    &format!("FOR {next}"),
                    word.position,
                    "Locking clauses are not allowed.",
                ));
            }
        }
        if keyword == "LOCK"
            && words
                .get(index + 1)
                .map(|next| next.text.eq_ignore_ascii_case("IN"))
                .unwrap_or(false)
            && words
                .get(index + 2)
                .map(|next| next.text.eq_ignore_ascii_case("SHARE"))
                .unwrap_or(false)
            && words
                .get(index + 3)
                .map(|next| next.text.eq_ignore_ascii_case("MODE"))
                .unwrap_or(false)
        {
            return Err(rejected(
                "LOCK_CLAUSE",
                "LOCK IN SHARE MODE",
                word.position,
                "Locking clauses are not allowed.",
            ));
        }
    }

    if let Some(token) = find_select_star(&tokens) {
        return Err(select_star_rejected(token));
    }

    Ok(GuardReport {
        normalized_first_keyword: first_keyword,
    })
}

fn select_star_rejected(token: &Token) -> CosmicError {
    CosmicError::new(
        "SQL_REJECTED",
        "SELECT * is not allowed by Cosmic KSQL; list columns explicitly.",
    )
    .with_details(json!({
        "reason": "SELECT_STAR",
        "keyword": "*",
        "position": token.position,
    }))
    .with_hint(
        "List column names explicitly; run `sql columns --table <表名> --db-route <route>` \
         to inspect columns.",
    )
}

/// 检测 `SELECT *`、`SELECT DISTINCT *`、`SELECT t.*` 与选择列表逗号后的星号。
fn find_select_star(tokens: &[Token]) -> Option<&Token> {
    for (index, token) in tokens.iter().enumerate() {
        if token.kind != TokenKind::Word || !token.text.eq_ignore_ascii_case("SELECT") {
            continue;
        }
        let mut next = index + 1;
        while let Some(candidate) = tokens.get(next) {
            if candidate.kind == TokenKind::Word
                && (candidate.text.eq_ignore_ascii_case("DISTINCT")
                    || candidate.text.eq_ignore_ascii_case("ALL"))
            {
                next += 1;
                continue;
            }
            break;
        }
        if let Some(star) = star_at(tokens, next) {
            return Some(star);
        }
        let mut cursor = next;
        while let Some(candidate) = tokens.get(cursor) {
            if candidate.kind == TokenKind::Word
                && matches!(
                    candidate.text.to_ascii_uppercase().as_str(),
                    "FROM"
                        | "WHERE"
                        | "GROUP"
                        | "ORDER"
                        | "HAVING"
                        | "UNION"
                        | "INTERSECT"
                        | "EXCEPT"
                )
            {
                break;
            }
            if candidate.kind == TokenKind::Comma
                && let Some(star) = star_at(tokens, cursor + 1)
            {
                return Some(star);
            }
            cursor += 1;
        }
    }
    None
}

fn star_at(tokens: &[Token], index: usize) -> Option<&Token> {
    let token = tokens.get(index)?;
    if token.kind == TokenKind::Star {
        return Some(token);
    }
    if token.kind == TokenKind::Word
        && tokens
            .get(index + 1)
            .is_some_and(|dot| dot.kind == TokenKind::Dot)
        && tokens
            .get(index + 2)
            .is_some_and(|star| star.kind == TokenKind::Star)
    {
        return tokens.get(index + 2);
    }
    None
}

fn classify_keyword(keyword: &str) -> Option<(&'static str, &str)> {
    let reason = match keyword {
        "INSERT" | "UPDATE" | "DELETE" | "MERGE" | "UPSERT" => "DML_KEYWORD",
        "CREATE" | "ALTER" | "DROP" | "TRUNCATE" | "RENAME" => "DDL_KEYWORD",
        "GRANT" | "REVOKE" => "PRIVILEGE_KEYWORD",
        "CALL" | "EXEC" | "EXECUTE" | "DECLARE" | "SET" | "USE" => "PROCEDURE_KEYWORD",
        "SHOW" | "DESC" | "DESCRIBE" | "EXPLAIN" => "NON_SELECT_KEYWORD",
        "INTO" | "OUTFILE" | "DUMPFILE" | "LOAD_FILE" | "OPENROWSET" | "OPENQUERY" | "BULK" => {
            "FILE_KEYWORD"
        }
        "WAITFOR" | "SLEEP" | "BENCHMARK" => "DELAY_FUNCTION",
        _ => return None,
    };
    Some((reason, keyword))
}

/// 语句内部的拒绝关键字：`SHOW`/`DESC`/`DESCRIBE`/`EXPLAIN` 只在首 token 判定。
fn classify_in_statement(keyword: &str) -> Option<(&'static str, &str)> {
    let (reason, keyword) = classify_keyword(keyword)?;
    if reason == "NON_SELECT_KEYWORD" {
        return None;
    }
    Some((reason, keyword))
}

fn rejected(reason: &str, keyword: &str, position: usize, message: &str) -> CosmicError {
    CosmicError::new("SQL_REJECTED", message)
        .with_details(json!({
            "reason": reason,
            "keyword": keyword,
            "position": position,
        }))
        .with_hint("Remove the write statement or use --dry-run to validate.")
}

fn is_identifier_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_' || ch == '$'
}

/// 词法扫描：跳过字符串与注释，保留词、分号与占位符。
fn lex(sql_text: &str) -> Result<Vec<Token>, CosmicError> {
    let chars: Vec<char> = sql_text.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0usize;
    while index < chars.len() {
        let ch = chars[index];
        if ch.is_whitespace() {
            index += 1;
            continue;
        }
        if ch == '-' && chars.get(index + 1) == Some(&'-') {
            index += 2;
            while index < chars.len() && chars[index] != '\n' {
                index += 1;
            }
            continue;
        }
        if ch == '/' && chars.get(index + 1) == Some(&'*') {
            let start = index;
            index += 2;
            let mut closed = false;
            while index + 1 < chars.len() {
                if chars[index] == '*' && chars[index + 1] == '/' {
                    index += 2;
                    closed = true;
                    break;
                }
                index += 1;
            }
            if !closed {
                return Err(unterminated("UNTERMINATED_COMMENT", "/*", start));
            }
            continue;
        }
        if ch == '\'' {
            let start = index;
            index += 1;
            let mut closed = false;
            while index < chars.len() {
                match chars[index] {
                    '\\' => index += 2,
                    '\'' => {
                        if chars.get(index + 1) == Some(&'\'') {
                            index += 2;
                        } else {
                            index += 1;
                            closed = true;
                            break;
                        }
                    }
                    _ => index += 1,
                }
            }
            if !closed {
                return Err(unterminated("UNTERMINATED_STRING", "'", start));
            }
            tokens.push(Token {
                text: "literal".to_string(),
                position: start,
                kind: TokenKind::Literal,
            });
            continue;
        }
        if ch == '"' {
            let start = index;
            index += 1;
            let mut closed = false;
            while index < chars.len() {
                match chars[index] {
                    '\\' => index += 2,
                    '"' => {
                        if chars.get(index + 1) == Some(&'"') {
                            index += 2;
                        } else {
                            index += 1;
                            closed = true;
                            break;
                        }
                    }
                    _ => index += 1,
                }
            }
            if !closed {
                return Err(unterminated("UNTERMINATED_STRING", "\"", start));
            }
            tokens.push(Token {
                text: "literal".to_string(),
                position: start,
                kind: TokenKind::Literal,
            });
            continue;
        }
        if ch == '`' {
            let start = index;
            index += 1;
            let mut closed = false;
            while index < chars.len() {
                match chars[index] {
                    '\\' => index += 2,
                    '`' => {
                        if chars.get(index + 1) == Some(&'`') {
                            index += 2;
                        } else {
                            index += 1;
                            closed = true;
                            break;
                        }
                    }
                    _ => index += 1,
                }
            }
            if !closed {
                return Err(unterminated("UNTERMINATED_STRING", "`", start));
            }
            tokens.push(Token {
                text: "literal".to_string(),
                position: start,
                kind: TokenKind::Literal,
            });
            continue;
        }
        if ch == ';' {
            tokens.push(Token {
                text: ";".to_string(),
                position: index,
                kind: TokenKind::Semicolon,
            });
            index += 1;
            continue;
        }
        if ch == '?' {
            tokens.push(Token {
                text: "?".to_string(),
                position: index,
                kind: TokenKind::Placeholder,
            });
            index += 1;
            continue;
        }
        if ch == '*' {
            tokens.push(Token {
                text: "*".to_string(),
                position: index,
                kind: TokenKind::Star,
            });
            index += 1;
            continue;
        }
        if ch == '.' {
            tokens.push(Token {
                text: ".".to_string(),
                position: index,
                kind: TokenKind::Dot,
            });
            index += 1;
            continue;
        }
        if ch == ',' {
            tokens.push(Token {
                text: ",".to_string(),
                position: index,
                kind: TokenKind::Comma,
            });
            index += 1;
            continue;
        }
        if is_identifier_char(ch) {
            let start = index;
            let mut text = String::new();
            while index < chars.len() && is_identifier_char(chars[index]) {
                text.push(chars[index]);
                index += 1;
            }
            tokens.push(Token {
                text,
                position: start,
                kind: TokenKind::Word,
            });
            continue;
        }
        index += 1;
    }
    Ok(tokens)
}

fn unterminated(reason: &str, keyword: &str, position: usize) -> CosmicError {
    CosmicError::new(
        "SQL_REJECTED",
        "SQL contains an unterminated string or comment.",
    )
    .with_details(json!({
        "reason": reason,
        "keyword": keyword,
        "position": position,
    }))
    .with_hint("Close the string or comment before executing.")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_allowed(sql: &str) {
        guard_read_only(sql).unwrap_or_else(|err| panic!("expected allowed: {sql} => {err}"));
    }

    fn assert_rejected(sql: &str, reason: &str) {
        let err = guard_read_only(sql).expect_err(sql);
        assert_eq!(err.code, "SQL_REJECTED", "sql={sql}");
        let details = err.details.expect("details");
        assert_eq!(details["reason"], reason, "sql={sql}");
        assert_eq!(err.exit_code, 7);
    }

    #[test]
    fn design_cases_are_covered() {
        assert_allowed("SELECT fid,fnumber FROM t_sec_user WHERE fid = 1;");
        assert_allowed("WITH x AS (SELECT 1 AS a) SELECT a FROM x;");
        assert_allowed("SELECT ';' AS s;");
        assert_allowed("SELECT 1; -- trailing");
        assert_rejected("SELECT 1; SELECT 2", "MULTI_STATEMENT");
        assert_rejected("UPDATE t SET a=1", "DML_KEYWORD");
        assert_rejected(
            "WITH x AS (DELETE FROM t RETURNING *) SELECT * FROM x",
            "DML_KEYWORD",
        );
        assert_rejected("SELECT * INTO new_t FROM t", "FILE_KEYWORD");
        assert_rejected("SELECT * FROM t FOR UPDATE", "LOCK_CLAUSE");
        assert_rejected("SHOW INDEX FROM t", "NON_SELECT_KEYWORD");
        assert_rejected("DESC t", "NON_SELECT_KEYWORD");
        assert_rejected("EXEC sp_helpindex 't'", "PROCEDURE_KEYWORD");
        assert_allowed("SELECT 1 -- ; DROP TABLE t");
        assert_allowed("SELECT 1 /* ; DROP TABLE t */");
        assert_allowed("SELECT \"update\" FROM t");
        assert_allowed("SELECT COUNT(*) FROM t");
        assert_allowed("SELECT a * b FROM t");
        assert_allowed("SELECT DISTINCT fid FROM t");
        assert_rejected("SELECT * FROM t ORDER BY a DESC", "SELECT_STAR");
    }

    #[test]
    fn select_star_variants_are_rejected() {
        assert_rejected("SELECT * FROM t", "SELECT_STAR");
        assert_rejected("SELECT DISTINCT * FROM t", "SELECT_STAR");
        assert_rejected("SELECT ALL * FROM t", "SELECT_STAR");
        assert_rejected("SELECT t.* FROM t", "SELECT_STAR");
        assert_rejected("SELECT fid, * FROM t", "SELECT_STAR");
        assert_rejected("WITH x AS (SELECT 1 AS a) SELECT * FROM x", "SELECT_STAR");
        assert_rejected("SELECT 'x' AS v, * FROM t", "SELECT_STAR");
        // 字面量在星号之前时不能误判为 SELECT *。
        assert_allowed("SELECT 'a', fid FROM t");
        assert_allowed("SELECT 1.5 * 2 FROM t");
        assert_allowed("SELECT \"a\" * 2 FROM t");
    }

    #[test]
    fn placeholder_has_dedicated_code() {
        let err = guard_read_only("SELECT * FROM t WHERE a = ?").expect_err("placeholder");
        assert_eq!(err.code, "SQL_PLACEHOLDER_NOT_SUPPORTED");
        assert_eq!(err.exit_code, 7);
    }

    #[test]
    fn empty_input_is_rejected() {
        let err = guard_read_only("  /* only comment */ ").expect_err("empty");
        assert_eq!(err.code, "SQL_EMPTY");
        assert_eq!(err.exit_code, 2);
    }

    #[test]
    fn more_write_forms_are_rejected() {
        assert_rejected("INSERT INTO t VALUES (1)", "DML_KEYWORD");
        assert_rejected("DROP TABLE t", "DDL_KEYWORD");
        assert_rejected("GRANT SELECT ON t TO u", "PRIVILEGE_KEYWORD");
        assert_rejected("SELECT * FROM t LOCK IN SHARE MODE", "LOCK_CLAUSE");
        assert_rejected("SELECT * FROM t FOR SHARE", "LOCK_CLAUSE");
        assert_rejected("SELECT SLEEP(10)", "DELAY_FUNCTION");
        assert_rejected("CALL proc()", "PROCEDURE_KEYWORD");
        assert_rejected("SELECT * FROM xp_cmdshell", "PROCEDURE_CALL");
    }

    #[test]
    fn allow_replace_function_but_reject_replace_into() {
        assert_allowed("SELECT REPLACE(name,'a','b') FROM t");
        assert_rejected("REPLACE INTO t VALUES (1)", "NON_SELECT_KEYWORD");
    }

    #[test]
    fn escapes_and_comments_do_not_leak_keywords() {
        assert_allowed("SELECT 'it\\'s ; DROP TABLE t' AS s");
        assert_allowed("SELECT \"a;b\" FROM t");
        assert_allowed("SELECT `update` FROM t");
    }

    #[test]
    fn leading_semicolon_is_multi_statement() {
        assert_rejected("; SELECT 1", "MULTI_STATEMENT");
    }
}

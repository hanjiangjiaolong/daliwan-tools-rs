//! SQL 美化（对应原版 SqlBeautifier / sql-formatter 的常用排版规则）。
//!
//! - 主要子句（SELECT / FROM / WHERE / GROUP BY / ORDER BY / HAVING / LIMIT / SET /
//!   VALUES / UPDATE / INSERT INTO / DELETE FROM / UNION 等）各占一行，子句内容缩进两格；
//! - SELECT / GROUP BY / ORDER BY / SET / VALUES / FROM 的逗号列表逐项换行；
//! - WHERE / HAVING 里的 AND / OR 换行对齐；
//! - `uppercase = true` 时保留字转大写，否则转小写；字符串、引号标识符、注释原样保留。

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum K {
    Word,
    Num,
    Str,
    Quoted,
    LineComment,
    BlockComment,
    Punct(u8),
    Op,
}

struct Tok<'a> {
    k: K,
    s: &'a str,
}

fn is_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}
fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b == b'@' || b >= 0x80
}
fn is_ident_part(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$' || b == b'@' || b >= 0x80
}
fn is_op(b: u8) -> bool {
    matches!(b, b'=' | b'<' | b'>' | b'!' | b'|' | b'+' | b'-' | b'*' | b'/' | b'%' | b'^' | b'~')
}

const RESERVED: &[&str] = &[
    "SELECT", "FROM", "WHERE", "AND", "OR", "NOT", "IN", "IS", "AS", "ON",
    "JOIN", "INNER", "LEFT", "RIGHT", "FULL", "OUTER", "CROSS", "USING",
    "GROUP", "BY", "ORDER", "HAVING", "LIMIT", "OFFSET", "UNION", "ALL", "DISTINCT",
    "INSERT", "INTO", "VALUES", "UPDATE", "SET", "DELETE", "REPLACE", "MERGE",
    "CREATE", "ALTER", "DROP", "TRUNCATE", "TABLE", "VIEW", "INDEX", "PRIMARY", "KEY",
    "FOREIGN", "REFERENCES", "CONSTRAINT", "UNIQUE", "DEFAULT", "CHECK", "AUTO_INCREMENT",
    "CASE", "WHEN", "THEN", "ELSE", "END", "EXISTS", "BETWEEN", "LIKE", "ILIKE",
    "ASC", "DESC", "WITH", "RECURSIVE", "OVER", "PARTITION", "WINDOW", "RETURNING",
    "INTERVAL", "COALESCE", "IF", "ELSEIF", "BEGIN", "COMMIT", "ROLLBACK",
    "INT", "INTEGER", "BIGINT", "SMALLINT", "TINYINT", "DECIMAL", "NUMERIC",
    "FLOAT", "DOUBLE", "REAL", "CHAR", "VARCHAR", "TEXT", "DATE", "DATETIME",
    "TIMESTAMP", "TIME", "BOOLEAN", "BOOL", "BLOB", "CLOB", "JSON", "BINARY", "VARBINARY",
    "NULL", "TRUE", "FALSE",
];

fn is_reserved(up: &str) -> bool {
    RESERVED.iter().any(|k| *k == up)
}

/// 常见函数名：勾选「关键字大写」时一并大写（与原版 sql-formatter 行为接近）。
const COMMON_FUNCS: &[&str] = &[
    "COUNT", "SUM", "AVG", "MIN", "MAX", "COALESCE", "IFNULL", "NOW", "CONCAT", "SUBSTR",
    "SUBSTRING", "LENGTH", "ROUND", "CAST", "TRIM", "UPPER", "LOWER", "DATE_FORMAT",
    "GROUP_CONCAT", "ROW_NUMBER", "RANK", "DENSE_RANK", "NVL", "TO_CHAR", "TO_DATE",
];

fn is_common_func(up: &str) -> bool {
    COMMON_FUNCS.iter().any(|f| *f == up)
}

/// 这些保留字后面的左括号属于语法括号，前面要留空格（`IN ('1', '2')`、`EXISTS (...)`）。
fn keyword_takes_space_before_paren(up: &str) -> bool {
    matches!(
        up,
        "IN" | "NOT" | "AND" | "OR" | "ON" | "AS" | "EXISTS" | "VALUES" | "WHERE" | "WHEN"
            | "THEN" | "ELSE" | "CASE" | "BETWEEN" | "LIKE" | "IS" | "UNION" | "ALL" | "ANY"
            | "FROM" | "SELECT" | "SET" | "HAVING" | "BY" | "RETURNING" | "USING" | "OVER"
            | "DISTINCT" | "JOIN"
    )
}

fn lex(sql: &str) -> Vec<Tok<'_>> {
    let b = sql.as_bytes();
    let n = b.len();
    let mut out: Vec<Tok<'_>> = Vec::new();
    let mut i = 0usize;
    while i < n {
        let c = b[i];
        if is_ws(c) {
            i += 1;
            continue;
        }
        // 行注释
        if (c == b'-' && i + 1 < n && b[i + 1] == b'-') || (c == b'#' && (i == 0 || is_ws(b[i - 1]))) {
            let start = i;
            while i < n && b[i] != b'\n' {
                i += 1;
            }
            let end = if i > start && b[i - 1] == b'\r' { i - 1 } else { i };
            out.push(Tok { k: K::LineComment, s: &sql[start..end] });
            continue;
        }
        // 块注释
        if c == b'/' && i + 1 < n && b[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < n && !(b[i] == b'*' && b[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(n);
            out.push(Tok { k: K::BlockComment, s: &sql[start..i] });
            continue;
        }
        // 引号内容
        if c == b'\'' || c == b'`' || c == b'"' {
            let quote = c;
            let start = i;
            i += 1;
            while i < n {
                let ch = b[i];
                if ch == b'\\' && quote == b'\'' && i + 1 < n {
                    i += 2;
                    continue;
                }
                if ch == quote {
                    if i + 1 < n && b[i + 1] == quote {
                        i += 2;
                        continue;
                    }
                    i += 1;
                    break;
                }
                i += 1;
            }
            let kind = if quote == b'\'' { K::Str } else { K::Quoted };
            out.push(Tok { k: kind, s: &sql[start..i] });
            continue;
        }
        // 数字
        if c.is_ascii_digit() || (c == b'.' && i + 1 < n && b[i + 1].is_ascii_digit()) {
            let start = i;
            while i < n && b[i].is_ascii_digit() {
                i += 1;
            }
            if i < n && b[i] == b'.' {
                i += 1;
                while i < n && b[i].is_ascii_digit() {
                    i += 1;
                }
            }
            if i < n && (b[i] == b'e' || b[i] == b'E') {
                let mark = i;
                i += 1;
                if i < n && (b[i] == b'+' || b[i] == b'-') {
                    i += 1;
                }
                if i < n && b[i].is_ascii_digit() {
                    while i < n && b[i].is_ascii_digit() {
                        i += 1;
                    }
                } else {
                    i = mark;
                }
            }
            out.push(Tok { k: K::Num, s: &sql[start..i] });
            continue;
        }
        // 标识符 / 关键字
        if is_ident_start(c) {
            let start = i;
            i += 1;
            while i < n && is_ident_part(b[i]) {
                i += 1;
            }
            out.push(Tok { k: K::Word, s: &sql[start..i] });
            continue;
        }
        // 运算符
        if is_op(c) {
            let start = i;
            i += 1;
            while i < n && is_op(b[i]) && i - start < 3 {
                i += 1;
            }
            out.push(Tok { k: K::Op, s: &sql[start..i] });
            continue;
        }
        out.push(Tok { k: K::Punct(c), s: &sql[i..i + 1] });
        i += 1;
    }
    out
}

struct Builder {
    lines: Vec<String>,
    cur: String,
    indent: usize,
}

impl Builder {
    fn new() -> Self {
        Builder { lines: Vec::new(), cur: String::new(), indent: 0 }
    }
    fn flush(&mut self) {
        let t = self.cur.trim_end().to_string();
        if !t.is_empty() {
            let mut s = String::with_capacity(t.len() + self.indent);
            for _ in 0..self.indent {
                s.push(' ');
            }
            s.push_str(&t);
            self.lines.push(s);
        }
        self.cur.clear();
    }
    fn line(&mut self, indent: usize) {
        self.flush();
        self.indent = indent;
    }
    fn cat(&mut self, s: &str) {
        self.cur.push_str(s);
    }
    fn push(&mut self, s: &str) {
        if !self.cur.is_empty() {
            let last = *self.cur.as_bytes().last().unwrap_or(&b' ');
            let first = *s.as_bytes().first().unwrap_or(&b' ');
            let no_space = matches!(last, b'(' | b'.')
                || matches!(first, b')' | b',' | b'.' | b';');
            if !no_space {
                self.cur.push(' ');
            }
        }
        self.cur.push_str(s);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Clause {
    None,
    SelectList,
    From,
    Join,
    Where,
    GroupBy,
    OrderBy,
    Having,
    Limit,
    Set,
    Values,
    Update,
    Insert,
    Delete,
    Union,
    Other,
}

impl Clause {
    fn breaks_on_comma(self) -> bool {
        matches!(self, Clause::SelectList | Clause::From | Clause::GroupBy | Clause::OrderBy | Clause::Set | Clause::Values)
    }
    fn is_condition(self) -> bool {
        matches!(self, Clause::Where | Clause::Having)
    }
}

/// 把一条 SQL 按常见风格重新排版。
pub fn format_sql(sql: &str, _dialect: crate::core::sql::SqlDialect, uppercase: bool) -> String {
    let toks = lex(sql);
    if toks.is_empty() {
        return sql.to_string();
    }
    let kw = |up: &str| -> String {
        if uppercase {
            up.to_string()
        } else {
            up.to_ascii_lowercase()
        }
    };
    let mut b = Builder::new();
    let mut depth: i32 = 0;
    let mut clause = Clause::None;
    let mut expect_body = false;
    let mut body_indent: usize = 2;
    let mut prev_word: Option<(String, bool)> = None; // (文本, 是否保留字)
    let mut prev_kind: Option<K> = None;
    let mut i = 0usize;
    let n = toks.len();

    while i < n {
        let t = &toks[i];

        // 注释：行注释跟在当前行尾后换行；块注释就地放入
        if t.k == K::LineComment {
            if expect_body {
                b.line(body_indent);
                expect_body = false;
            }
            b.push(t.s);
            b.flush();
            prev_kind = Some(K::LineComment);
            prev_word = None;
            i += 1;
            continue;
        }
        if t.k == K::BlockComment {
            if expect_body {
                b.line(body_indent);
                expect_body = false;
            }
            b.push(t.s);
            prev_kind = Some(K::BlockComment);
            prev_word = None;
            i += 1;
            continue;
        }
        if expect_body {
            b.line(body_indent);
            expect_body = false;
        }

        // 括号深度
        if t.k == K::Punct(b'(') {
            let attach = match &prev_word {
                Some((_, reserved)) => !*reserved,
                None => false,
            };
            if attach {
                b.cat("(");
            } else {
                b.push("(");
            }
            depth += 1;
            prev_kind = Some(K::Punct(b'('));
            prev_word = None;
            i += 1;
            continue;
        }
        if t.k == K::Punct(b')') {
            if depth > 0 {
                depth -= 1;
            }
            b.cat(")");
            prev_kind = Some(K::Punct(b')'));
            prev_word = None;
            i += 1;
            continue;
        }

        match t.k {
            K::Word => {
                let up = t.s.to_ascii_uppercase();
                let reserved = is_reserved(&up);
                if depth == 0 {
                    let next_up = |idx: usize| -> Option<String> {
                        toks.get(idx).filter(|x| x.k == K::Word).map(|x| x.s.to_ascii_uppercase())
                    };
                    let mut handled = true;
                    match up.as_str() {
                        "SELECT" => {
                            b.line(0);
                            b.push(&kw("SELECT"));
                            b.flush();
                            clause = Clause::SelectList;
                            body_indent = 2;
                            expect_body = true;
                        }
                        "FROM" => {
                            b.line(0);
                            b.push(&kw("FROM"));
                            b.flush();
                            clause = Clause::From;
                            body_indent = 2;
                            expect_body = true;
                        }
                        "WHERE" => {
                            b.line(0);
                            b.push(&kw("WHERE"));
                            b.flush();
                            clause = Clause::Where;
                            body_indent = 2;
                            expect_body = true;
                        }
                        "HAVING" => {
                            b.line(0);
                            b.push(&kw("HAVING"));
                            b.flush();
                            clause = Clause::Having;
                            body_indent = 2;
                            expect_body = true;
                        }
                        "GROUP" if next_up(i + 1).as_deref() == Some("BY") => {
                            b.line(0);
                            b.push(&format!("{} {}", kw("GROUP"), kw("BY")));
                            b.flush();
                            clause = Clause::GroupBy;
                            body_indent = 2;
                            expect_body = true;
                            i += 1;
                        }
                        "ORDER" if next_up(i + 1).as_deref() == Some("BY") => {
                            b.line(0);
                            b.push(&format!("{} {}", kw("ORDER"), kw("BY")));
                            b.flush();
                            clause = Clause::OrderBy;
                            body_indent = 2;
                            expect_body = true;
                            i += 1;
                        }
                        "LIMIT" | "OFFSET" => {
                            b.line(0);
                            b.push(&kw(&up));
                            b.flush();
                            clause = Clause::Limit;
                            body_indent = 2;
                            expect_body = true;
                        }
                        "SET" => {
                            b.line(0);
                            b.push(&kw("SET"));
                            b.flush();
                            clause = Clause::Set;
                            body_indent = 2;
                            expect_body = true;
                        }
                        "VALUES" => {
                            b.line(0);
                            b.push(&kw("VALUES"));
                            b.flush();
                            clause = Clause::Values;
                            body_indent = 2;
                            expect_body = true;
                        }
                        "UPDATE" => {
                            b.line(0);
                            b.push(&kw("UPDATE"));
                            b.flush();
                            clause = Clause::Update;
                            body_indent = 2;
                            expect_body = true;
                        }
                        "INSERT" if next_up(i + 1).as_deref() == Some("INTO") => {
                            b.line(0);
                            b.push(&format!("{} {}", kw("INSERT"), kw("INTO")));
                            b.flush();
                            clause = Clause::Insert;
                            body_indent = 2;
                            expect_body = true;
                            i += 1;
                        }
                        "DELETE" if next_up(i + 1).as_deref() == Some("FROM") => {
                            b.line(0);
                            b.push(&format!("{} {}", kw("DELETE"), kw("FROM")));
                            b.flush();
                            clause = Clause::Delete;
                            body_indent = 2;
                            expect_body = true;
                            i += 1;
                        }
                        "UNION" => {
                            let mut label = kw("UNION");
                            if next_up(i + 1).as_deref() == Some("ALL") {
                                label.push(' ');
                                label.push_str(&kw("ALL"));
                                i += 1;
                            }
                            b.line(0);
                            b.push(&label);
                            b.flush();
                            clause = Clause::Union;
                            expect_body = true;
                            body_indent = 0;
                        }
                        "JOIN" => {
                            b.line(2);
                            b.push(&kw("JOIN"));
                            clause = Clause::Join;
                            body_indent = 2;
                            expect_body = false;
                        }
                        "INNER" | "LEFT" | "RIGHT" | "FULL" | "CROSS" if {
                            let mut j = i + 1;
                            if next_up(j).as_deref() == Some("OUTER") {
                                j += 1;
                            }
                            next_up(j).as_deref() == Some("JOIN")
                        } => {
                            let mut label = kw(&up);
                            let mut j = i + 1;
                            if next_up(j).as_deref() == Some("OUTER") {
                                label.push(' ');
                                label.push_str(&kw("OUTER"));
                                j += 1;
                            }
                            label.push(' ');
                            label.push_str(&kw("JOIN"));
                            i = j;
                            b.line(2);
                            b.push(&label);
                            clause = Clause::Join;
                            body_indent = 2;
                            expect_body = false;
                        }
                        _ => handled = false,
                    }
                    if handled {
                        prev_kind = Some(K::Word);
                        prev_word = Some((up, true));
                        i += 1;
                        continue;
                    }
                    // WHERE / HAVING / JOIN 条件里的 AND / OR 换行对齐
                    if matches!(up.as_str(), "AND" | "OR") && (clause.is_condition() || clause == Clause::Join) {
                        let ind = if clause == Clause::Join { 4 } else { 2 };
                        b.line(ind);
                        b.push(&kw(&up));
                        prev_kind = Some(K::Word);
                        prev_word = Some((up, true));
                        i += 1;
                        continue;
                    }
                    if matches!(up.as_str(), "ON") && clause == Clause::Join {
                        b.line(4);
                        b.push(&kw("ON"));
                        prev_kind = Some(K::Word);
                        prev_word = Some((up, true));
                        i += 1;
                        continue;
                    }
                }
                // 函数名（后面紧跟左括号）保持贴括号；其余保留字按开关统一大小写
                let followed_by_paren = matches!(toks.get(i + 1), Some(x) if x.k == K::Punct(b'('));
                let is_func = followed_by_paren && reserved && !keyword_takes_space_before_paren(&up);
                let text = if is_func {
                    if uppercase { up.clone() } else { t.s.to_string() }
                } else if followed_by_paren && !reserved && uppercase && is_common_func(&up) {
                    up.clone()
                } else if reserved {
                    kw(&up)
                } else {
                    t.s.to_string()
                };
                b.push(&text);
                prev_kind = Some(K::Word);
                prev_word = Some((up, reserved && !is_func));
            }
            K::Punct(b',') => {
                b.cat(",");
                if depth == 0 && clause.breaks_on_comma() {
                    b.line(2);
                }
                prev_kind = Some(K::Punct(b','));
                prev_word = None;
            }
            K::Punct(b'.') => {
                b.cat(".");
                prev_kind = Some(K::Punct(b'.'));
                prev_word = None;
            }
            K::Punct(b';') => {
                b.cat(";");
                b.flush();
                clause = Clause::None;
                prev_kind = Some(K::Punct(b';'));
                prev_word = None;
            }
            _ => {
                b.push(t.s);
                prev_kind = Some(t.k);
                prev_word = None;
            }
        }
        i += 1;
    }
    b.flush();
    let _ = prev_kind;
    b.lines.join("\n").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::sql::SqlDialect;

    #[test]
    fn format_select_pretty() {
        let sql = "select id,name,status from t_order where user_id = 10086 and status in ('1', '2') order by id desc";
        let out = format_sql(sql, SqlDialect::MySql, true);
        let expected = "SELECT\n  id,\n  name,\n  status\nFROM\n  t_order\nWHERE\n  user_id = 10086\n  AND status IN ('1', '2')\nORDER BY\n  id DESC";
        assert_eq!(out, expected);
    }

    #[test]
    fn format_lowercase_keywords_and_join() {
        let sql = "SELECT a.id FROM t_order a LEFT JOIN t_user u ON a.user_id = u.id WHERE a.x = 1";
        let out = format_sql(sql, SqlDialect::MySql, false);
        assert_eq!(
            out,
            "select\n  a.id\nfrom\n  t_order a\n  left join t_user u\n    on a.user_id = u.id\nwhere\n  a.x = 1"
        );
    }

    #[test]
    fn format_update_and_strings_untouched() {
        let sql = "update t_user set name = 'a,b -- c', age = 3 where id = 7";
        let out = format_sql(sql, SqlDialect::MySql, true);
        assert_eq!(out, "UPDATE\n  t_user\nSET\n  name = 'a,b -- c',\n  age = 3\nWHERE\n  id = 7");
    }

    #[test]
    fn format_keeps_function_call_tight() {
        let sql = "select count(*), coalesce(name, 'x') from t_user";
        let out = format_sql(sql, SqlDialect::MySql, true);
        assert!(out.contains("COUNT(*)"), "{out}");
        assert!(out.contains("COALESCE(name, 'x')"), "{out}");
    }
}
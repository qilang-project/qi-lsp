//! 基于文本扫描的声明定位 —— 跳转/悬停的可靠数据源。
//!
//! 为什么不用 AST span：编译器语法把所有声明的 span 设成 Default(0,0)（解析器不记录源位置），
//! 所以 AST 路径的「跳转」永远指向文件开头、悬停拿不到东西。这里直接在文档文本里找声明，
//! 算出正确的 UTF-16 行列，给跳转/悬停用。等语法补齐 span 后可换回 AST 路径。

/// Qi 标识符字符：CJK / 字母数字 / 下划线
fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// 某行内，给定字节下标处的 UTF-16 列号（LSP position 用 UTF-16 单位）。
fn utf16_col(line: &str, byte_idx: usize) -> u32 {
    let mut col = 0u32;
    for (b, c) in line.char_indices() {
        if b >= byte_idx {
            break;
        }
        col += c.len_utf16() as u32;
    }
    col
}

/// 符号的 UTF-16 长度
fn utf16_len(s: &str) -> u32 {
    s.chars().map(|c| c.len_utf16() as u32).sum()
}

/// 一处声明的定位结果。
pub struct DeclHit {
    /// 声明所在行号（0 起）
    pub line: u32,
    /// 符号名起始列（UTF-16）
    pub start_char: u32,
    /// 符号名结束列（UTF-16）
    pub end_char: u32,
    /// 声明所在行（去首尾空白），用于悬停预览
    pub decl_line: String,
    /// 声明种类中文名（函数/变量/类型…）
    pub kind: &'static str,
}

const DECL_KEYWORDS: &[(&str, &str)] = &[
    ("函数", "函数"),
    ("变量", "变量"),
    ("常量", "常量"),
    ("类型", "类型"),
    ("结构", "结构体"),
    ("枚举", "枚举"),
];

/// 在文档文本里找 `symbol` 的声明。扫描每行，匹配 `关键字 <空白> symbol`（整词），
/// 覆盖 公开/异步 前缀（它们在关键字之前，不影响 `关键字 symbol` 子串）。
pub fn find_declaration(content: &str, symbol: &str) -> Option<DeclHit> {
    if symbol.is_empty() {
        return None;
    }
    for (li, line) in content.lines().enumerate() {
        for (kw, kind) in DECL_KEYWORDS {
            let mut from = 0;
            while let Some(rel) = line[from..].find(kw) {
                let after_kw = from + rel + kw.len();
                let rest = &line[after_kw..];
                let trimmed = rest.trim_start();
                let ws = rest.len() - trimmed.len();
                // 关键字后必须有空白才算「关键字 名字」，避免把 名字 里含关键字的情况误命中
                if ws > 0 && trimmed.starts_with(symbol) {
                    let next = trimmed[symbol.len()..].chars().next();
                    if next.map_or(true, |c| !is_ident_char(c)) {
                        let sym_byte = after_kw + ws;
                        let start_char = utf16_col(line, sym_byte);
                        return Some(DeclHit {
                            line: li as u32,
                            start_char,
                            end_char: start_char + utf16_len(symbol),
                            decl_line: line.trim().to_string(),
                            kind,
                        });
                    }
                }
                from = after_kw;
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_cjk_function() {
        let src = "包 主程序;\n函数 翻倍(n: 整数) : 整数 { 返回 n * 2; }\n函数 入口() { 变量 d = 翻倍(3); }\n";
        let hit = find_declaration(src, "翻倍").unwrap();
        assert_eq!(hit.line, 1);
        // 「函数 」= 函(2)+空格(1) → UTF-16 列 3
        assert_eq!(hit.start_char, 3);
        assert_eq!(hit.kind, "函数");
    }

    #[test]
    fn finds_variable_not_substring() {
        let src = "函数 翻倍2() {}\n变量 翻倍 = 1;\n";
        let hit = find_declaration(src, "翻倍").unwrap();
        // 应命中第 1 行的 变量 翻倍，而不是 函数 翻倍2（整词校验）
        assert_eq!(hit.line, 1);
        assert_eq!(hit.kind, "变量");
    }
}

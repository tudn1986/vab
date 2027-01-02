use sqlx::AssertSqlSafe;

pub(crate) type Sql = AssertSqlSafe<String>;

pub(crate) fn sql(parts: &[&'static str]) -> AssertSqlSafe<String> {
    AssertSqlSafe(parts.concat())
}

#[cfg(test)]
mod tests {
    use super::sql;

    const SELECT: &str = "SELECT 1";

    #[test]
    fn joins_literal_and_const_fragments() {
        let sqlx::AssertSqlSafe(s) = sql(&[SELECT, " WHERE x = ?1"]);
        assert_eq!(s, "SELECT 1 WHERE x = ?1");
    }
}

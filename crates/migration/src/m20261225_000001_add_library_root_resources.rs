use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

const CREATE_LIBRARY_ROOTS: &str = r#"
INSERT INTO resources
    (name, description, lid, create_datetime, last_update_datetime, level, cover, parent_rid, node_key)
SELECT
    COALESCE(l.name, CONCAT('Library ', l.lid)),
    l.description,
    l.lid,
    CURRENT_TIMESTAMP,
    CURRENT_TIMESTAMP,
    0,
    NULL,
    NULL,
    CONCAT('library:', l.lid)
FROM libraries l
WHERE NOT EXISTS (
    SELECT 1 FROM resources r
    WHERE r.lid = l.lid AND r.node_key = CONCAT('library:', l.lid)
)
"#;

const REPARENT_TOP_LEVEL: &str = r#"
UPDATE resources child
JOIN resources root
    ON root.lid = child.lid
   AND root.node_key = CONCAT('library:', child.lid)
SET child.parent_rid = root.rid
WHERE child.parent_rid IS NULL
  AND child.node_key IS NOT NULL
  AND child.node_key NOT LIKE 'library:%'
"#;

const UNPARENT_TOP_LEVEL: &str = r#"
UPDATE resources child
JOIN resources root
    ON root.rid = child.parent_rid
   AND root.node_key LIKE 'library:%'
SET child.parent_rid = NULL
"#;

const DELETE_LIBRARY_ROOTS: &str = "DELETE FROM resources WHERE node_key LIKE 'library:%'";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        db.execute_unprepared(CREATE_LIBRARY_ROOTS).await?;
        db.execute_unprepared(REPARENT_TOP_LEVEL).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        db.execute_unprepared(UNPARENT_TOP_LEVEL).await?;
        db.execute_unprepared(DELETE_LIBRARY_ROOTS).await?;
        Ok(())
    }
}

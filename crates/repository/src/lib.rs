//! Database access for the application.
//!
//! Application crates depend on this crate for persistence operations rather
//! than issuing ORM queries themselves.

use entities::prelude::*;
use entities::{note, password, refresh_tokens, user};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Database, DatabaseConnection, DbErr, EntityTrait, QueryFilter,
};
use sea_orm::{DatabaseTransaction, ExprTrait, Set, TransactionTrait};
use uuid::Uuid;

#[derive(Clone, Debug)]
pub struct Repository {
    connection: DatabaseConnection,
}

impl From<DatabaseConnection> for Repository {
    fn from(connection: DatabaseConnection) -> Self {
        Self::new(connection)
    }
}

impl Repository {
    pub fn new(connection: DatabaseConnection) -> Self {
        Self { connection }
    }

    pub async fn connect(url: &str) -> Result<Self, DbErr> {
        Database::connect(url).await.map(Self::new)
    }

    pub async fn get_notes(&self, user_id: Uuid) -> Result<Vec<note::Model>, DbErr> {
        note::Entity::find()
            .filter(note::Column::UserId.eq(user_id))
            .all(&self.connection)
            .await
    }

    pub async fn get_note(&self, id: Uuid, user_id: Uuid) -> Result<Option<note::Model>, DbErr> {
        note::Entity::find()
            .filter(note::Column::Id.eq(id))
            .filter(note::Column::UserId.eq(user_id))
            .one(&self.connection)
            .await
    }

    pub async fn create_note(&self, model: note::ActiveModel) -> Result<note::Model, DbErr> {
        model.insert(&self.connection).await
    }

    pub async fn update_note(
        &self,
        id: Uuid,
        model: note::ActiveModel,
    ) -> Result<note::Model, DbErr> {
        let mut model = model;
        model.id = sea_orm::ActiveValue::Set(id);
        model.update(&self.connection).await
    }

    pub async fn create_summary_note(
        &self,
        model: note::ActiveModel,
    ) -> Result<note::Model, DbErr> {
        model.insert(&self.connection).await
    }

    pub async fn find_user_by_email(&self, email: &str) -> Result<Option<user::Model>, DbErr> {
        user::Entity::find()
            .filter(user::Column::Email.eq(email))
            .one(&self.connection)
            .await
    }

    pub async fn find_user_with_password(
        &self,
        email: &str,
    ) -> Result<Option<(user::Model, Option<password::Model>)>, DbErr> {
        User::find()
            .filter(user::Column::Email.eq(email))
            .find_also_related(password::Entity)
            .one(&self.connection)
            .await
    }

    pub async fn find_user_by_email_or_username(
        &self,
        email: &str,
        username: &str,
    ) -> Result<Option<user::Model>, DbErr> {
        User::find()
            .filter(
                sea_orm::prelude::Expr::col(user::Column::Email)
                    .eq(email)
                    .or(sea_orm::prelude::Expr::col(user::Column::Username).eq(username)),
            )
            .one(&self.connection)
            .await
    }

    pub async fn create_password_user(
        &self,
        username: String,
        email: String,
        hashed: String,
    ) -> Result<user::Model, DbErr> {
        let txn = self.connection.begin().await?;
        let inserted = user::ActiveModel {
            username: Set(username),
            email: Set(email),
            ..Default::default()
        }
        .insert(&txn)
        .await?;
        password::ActiveModel {
            user_id: Set(inserted.id),
            content: Set(hashed),
            ..Default::default()
        }
        .insert(&txn)
        .await?;
        txn.commit().await?;
        Ok(inserted)
    }

    pub async fn insert_refresh_token(
        &self,
        token: refresh_tokens::ActiveModel,
    ) -> Result<refresh_tokens::Model, DbErr> {
        token.insert(&self.connection).await
    }

    pub async fn get_refresh_token(
        &self,
        id: Uuid,
    ) -> Result<Option<refresh_tokens::Model>, DbErr> {
        refresh_tokens::Entity::find_by_id(id)
            .one(&self.connection)
            .await
    }

    pub async fn delete_refresh_token(&self, id: Uuid) -> Result<(), DbErr> {
        refresh_tokens::Entity::delete_by_id(id)
            .exec(&self.connection)
            .await?;
        Ok(())
    }

    pub async fn find_user(&self, id: Uuid) -> Result<Option<user::Model>, DbErr> {
        user::Entity::find_by_id(id).one(&self.connection).await
    }

    pub async fn rotate_refresh_token(
        &self,
        old_id: Uuid,
        token: refresh_tokens::ActiveModel,
    ) -> Result<(), DbErr> {
        let txn: DatabaseTransaction = self.connection.begin().await?;
        refresh_tokens::Entity::delete_by_id(old_id)
            .exec(&txn)
            .await?;
        token.insert(&txn).await?;
        txn.commit().await
    }

    pub async fn find_oauth_user(
        &self,
        email: &str,
    ) -> Result<Option<(user::Model, Option<entities::oauth2::Model>)>, DbErr> {
        User::find()
            .filter(user::Column::Email.eq(email))
            .find_also_related(entities::oauth2::Entity)
            .one(&self.connection)
            .await
    }

    pub async fn create_oauth_user(
        &self,
        user_model: user::ActiveModel,
        oauth_model: entities::oauth2::ActiveModel,
    ) -> Result<user::Model, DbErr> {
        let txn = self.connection.begin().await?;
        let inserted = user_model.insert(&txn).await?;
        let mut oauth_model = oauth_model;
        oauth_model.user_id = Set(inserted.id);
        oauth_model.insert(&txn).await?;
        txn.commit().await?;
        Ok(inserted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use entities::sea_orm_active_enums::UserType;
    use sea_orm::{ActiveValue::Set, DbBackend, MockDatabase};

    fn note_model(id: Uuid, user_id: Uuid, title: &str, content: &str) -> note::Model {
        let now = Utc::now().naive_utc();
        note::Model {
            id,
            version: "1".to_owned(),
            title: title.to_owned(),
            user_id,
            content: content.to_owned(),
            created_at: now,
            updated_at: now,
            deleted_at: None,
            archived: false,
            pinned: false,
            subject: None,
            description: None,
            learning_objectives: None,
            coverage_notes: None,
            tags: None,
        }
    }

    #[tokio::test]
    async fn get_note_scopes_lookup_to_note_and_owner() {
        let connection = MockDatabase::new(DbBackend::Postgres)
            .append_query_results([Vec::<note::Model>::new()])
            .into_connection();
        let repository = Repository::new(connection);
        let note_id = Uuid::new_v4();
        let owner_id = Uuid::new_v4();

        assert!(
            repository
                .get_note(note_id, owner_id)
                .await
                .expect("query should succeed")
                .is_none()
        );

        let log = repository.connection.into_transaction_log();
        let sql = &log[0].statements()[0].sql;
        assert!(sql.contains("\"id\""));
        assert!(sql.contains("\"user_id\""));
    }

    #[tokio::test]
    async fn update_note_executes_one_returning_query() {
        let note_id = Uuid::new_v4();
        let owner_id = Uuid::new_v4();
        let updated = note_model(note_id, owner_id, "Updated title", "Updated content");
        let connection = MockDatabase::new(DbBackend::Postgres)
            .append_query_results([[updated.clone()]])
            .into_connection();
        let repository = Repository::new(connection);
        let patch = note::ActiveModel {
            title: Set(updated.title.clone()),
            content: Set(updated.content.clone()),
            ..Default::default()
        };

        let result = repository
            .update_note(note_id, patch)
            .await
            .expect("update should succeed");
        assert_eq!(result, updated);

        let log = repository.connection.into_transaction_log();
        assert_eq!(log.len(), 1, "update should not issue a preflight lookup");
        assert!(log[0].statements()[0].sql.starts_with("UPDATE"));
    }

    #[tokio::test]
    async fn create_password_user_commits_both_inserts_together() {
        let inserted_user_id = Uuid::new_v4();
        let inserted_user = user::Model {
            id: inserted_user_id,
            username: "alice".to_owned(),
            email: "alice@example.com".to_owned(),
            user_type: UserType::Regular,
        };
        let inserted_password = password::Model {
            id: Uuid::new_v4(),
            user_id: inserted_user_id,
            content: "hashed".to_owned(),
        };
        let connection = MockDatabase::new(DbBackend::Postgres)
            .append_query_results([[inserted_user.clone()]])
            .append_query_results([[inserted_password]])
            .into_connection();
        let repository = Repository::new(connection);

        let result = repository
            .create_password_user(
                "alice".to_owned(),
                "alice@example.com".to_owned(),
                "hashed".to_owned(),
            )
            .await
            .expect("signup transaction should succeed");
        assert_eq!(result, inserted_user);

        let log = repository.connection.into_transaction_log();
        assert_eq!(log.len(), 1, "both inserts should share one transaction");
        let statements = log[0].statements();
        assert_eq!(statements.first().unwrap().sql, "BEGIN");
        assert!(statements[1].sql.starts_with("INSERT INTO \"user\""));
        assert!(statements[2].sql.starts_with("INSERT INTO \"password\""));
        assert_eq!(statements.last().unwrap().sql, "COMMIT");
    }
}

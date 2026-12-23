use std::{collections::HashMap, sync::Mutex};

use domain::{
    UserId,
    identity::{
        Consumed, Email, IdentityError, NextRefreshToken, RefreshRecord, RefreshStore, User,
        UserStore,
    },
};

#[derive(Default)]
pub struct IdentityMemoryStore {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    users: HashMap<UserId, User>,
    tokens: HashMap<Vec<u8>, (RefreshRecord, bool)>, // (record, used)
}

#[async_trait::async_trait]
impl UserStore for IdentityMemoryStore {
    async fn create(&self, user: &User) -> Result<(), IdentityError> {
        let mut state = self.state.lock().unwrap();
        if state.users.values().any(|u| u.email() == user.email()) {
            return Err(IdentityError::EmailTaken);
        }
        state.users.insert(user.id(), user.clone());
        Ok(())
    }

    async fn by_email(&self, email: &Email) -> Result<Option<User>, IdentityError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .users
            .values()
            .find(|u| u.email() == email)
            .cloned())
    }

    async fn by_id(&self, id: UserId) -> Result<Option<User>, IdentityError> {
        Ok(self.state.lock().unwrap().users.get(&id).cloned())
    }
}

#[async_trait::async_trait]
impl RefreshStore for IdentityMemoryStore {
    async fn insert(&self, record: &RefreshRecord) -> Result<(), IdentityError> {
        let mut state = self.state.lock().unwrap();
        state
            .tokens
            .insert(record.token_hash.clone(), (record.clone(), false));
        Ok(())
    }

    async fn rotate(
        &self,
        token_hash: &[u8],
        next: &NextRefreshToken,
        now: i64,
    ) -> Result<Consumed, IdentityError> {
        let mut state = self.state.lock().unwrap();
        let Some((record, used)) = state.tokens.get_mut(token_hash) else {
            return Ok(Consumed::Unknown);
        };
        if *used {
            let family = record.family;
            state.tokens.retain(|_, (r, _)| r.family != family);
            return Ok(Consumed::Reused);
        }
        if record.expires_at <= now {
            return Ok(Consumed::Unknown);
        }
        *used = true;
        let (user_id, family) = (record.user_id, record.family);
        let next = RefreshRecord {
            token_hash: next.token_hash.clone(),
            family,
            user_id,
            expires_at: next.expires_at,
        };
        state.tokens.insert(next.token_hash.clone(), (next, false));
        Ok(Consumed::Rotated { user_id, family })
    }

    async fn revoke_user(&self, user_id: UserId) -> Result<(), IdentityError> {
        self.state
            .lock()
            .unwrap()
            .tokens
            .retain(|_, (r, _)| r.user_id != user_id);
        Ok(())
    }

    async fn revoke_family(&self, token_hash: &[u8]) -> Result<(), IdentityError> {
        let mut state = self.state.lock().unwrap();
        if let Some(family) = state.tokens.get(token_hash).map(|(r, _)| r.family) {
            state.tokens.retain(|_, (r, _)| r.family != family);
        }
        Ok(())
    }
}

use axum::{
    Json,
    extract::{Path, State},
};
use protect_axum::authorities::AuthDetails;

use argon2::{Argon2, PasswordHasher};
use log::*;
use tokio::task;

use crate::{
    api::{
        auth::verify_current_password,
        routes::{AuthUser, ensure_any_authority},
        state::AppState,
    },
    db::{
        handles,
        models::{Role, User},
    },
    utils::{check_new_password, errors::ServiceError},
};

/// From here on all request **must** contain the authorization header:\
/// `"Authorization: Bearer <TOKEN>"`
/// **Get current User**
///
/// ```BASH
/// curl -X GET 'http://127.0.0.1:8787/api/user' -H 'Content-Type: application/json' \
/// -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn get_user(
    State(state): State<AppState>,
    user: AuthUser,
    details: AuthDetails<Role>,
) -> Result<Json<User>, ServiceError> {
    ensure_any_authority(
        &details,
        &[&Role::GlobalAdmin, &Role::ChannelAdmin, &Role::User],
    )?;

    match handles::select_user(&state.pool, user.id).await {
        Ok(user) => Ok(Json(user)),
        Err(e) => {
            error!("{e}");
            Err(ServiceError::InternalServerError)
        }
    }
}

/// **Get User by ID**
///
/// ```BASH
/// curl -X GET 'http://127.0.0.1:8787/api/user/2' -H 'Content-Type: application/json' \
/// -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn get_by_name(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    _user: AuthUser,
    details: AuthDetails<Role>,
) -> Result<Json<User>, ServiceError> {
    ensure_any_authority(&details, &[&Role::GlobalAdmin])?;

    match handles::select_user(&state.pool, id).await {
        Ok(user) => Ok(Json(user)),
        Err(e) => {
            error!("{e}");
            Err(ServiceError::InternalServerError)
        }
    }
}

// **Get all User**
///
/// ```BASH
/// curl -X GET 'http://127.0.0.1:8787/api/users' -H 'Content-Type: application/json' \
/// -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn get_users(
    State(state): State<AppState>,
    _user: AuthUser,
    details: AuthDetails<Role>,
) -> Result<Json<Vec<User>>, ServiceError> {
    ensure_any_authority(&details, &[&Role::GlobalAdmin])?;

    match handles::select_users(&state.pool).await {
        Ok(users) => Ok(Json(users)),
        Err(e) => {
            error!("{e}");
            Err(ServiceError::InternalServerError)
        }
    }
}

/// **Update current User**
///
/// Users changing their own password or e-mail also give the password they
/// have now, in `current_password`.
///
/// ```BASH
/// curl -X PUT http://127.0.0.1:8787/api/user/1 -H 'Content-Type: application/json' \
/// -d '{"mail": "<MAIL>", "password": "<PASS>", "current_password": "<CURRENT PASS>"}' \
/// -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn update_user(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    user: AuthUser,
    details: AuthDetails<Role>,
    Json(data): Json<User>,
) -> Result<&'static str, ServiceError> {
    ensure_any_authority(
        &details,
        &[&Role::GlobalAdmin, &Role::ChannelAdmin, &Role::User],
    )?;
    user.ensure_self_or_admin(id)?;

    // Channel assignments are a privileged operation: a non-admin editing
    // their own account must not be able to grant themselves access to other
    // channels. Only a global admin may change `channel_ids`.
    let update_channels = user.is_global_admin();
    // A global admin can change the role of other users, never their own.
    let role_id = data
        .role_id
        .filter(|_| user.is_global_admin() && user.id != id);

    if role_id.is_some_and(|role| !(1..=3).contains(&role)) {
        return Err(ServiceError::BadRequest("Unknown role".to_string()));
    }

    // A request without `channel_ids` leaves the saved channels as they are.
    let channel_ids = data.channel_ids.clone().filter(|_| update_channels);
    // Like channels, what an operator may use is only a global admin's to
    // change; a request without `areas` leaves the saved list as it is.
    let areas = data.areas.clone().filter(|_| user.is_global_admin());
    let two_factor = user.is_global_admin().then_some(data.two_factor);
    let mail = data.mail.clone();

    if !data.password.is_empty() {
        check_new_password(&data.password)?;
    }

    // Their own password or e-mail (where sign-in codes go) only with the
    // password they have now: an open session alone cannot take the account
    // over. A global admin changes another user's without it.
    if user.id == id {
        let saved = handles::select_credentials(&state.pool, id).await?;
        let new_mail = mail
            .as_deref()
            .is_some_and(|mail| mail != saved.mail.as_deref().unwrap_or_default());

        if !data.password.is_empty() || new_mail {
            verify_current_password(&saved, &data.current_password).await?;
        }
    }

    let password_hash = if data.password.is_empty() {
        None
    } else {
        let password_hash = task::spawn_blocking(move || {
            Argon2::default()
                .hash_password(data.password.clone().as_bytes())
                .map(|p| p.to_string())
        })
        .await?
        .map_err(|e| ServiceError::Conflict(e.to_string()))?;

        Some(password_hash)
    };

    handles::update_user_with_channels(
        &state.pool,
        id,
        two_factor,
        mail,
        password_hash,
        channel_ids,
    )
    .await?;

    if let Some(role_id) = role_id {
        handles::update_user_role(&state.pool, id, role_id).await?;
    }

    if let Some(areas) = areas {
        handles::update_user_areas(&state.pool, id, areas.as_deref()).await?;
    }

    Ok("Update Success")
}

/// **Add User**
///
/// ```BASH
/// curl -X POST 'http://127.0.0.1:8787/api/user' -H 'Content-Type: application/json' \
/// -d '{"mail": "<MAIL>", "username": "<USER>", "password": "<PASS>", "role_id": 1, "channel_id": 1}' \
/// -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn add_user(
    State(state): State<AppState>,
    _user: AuthUser,
    details: AuthDetails<Role>,
    Json(data): Json<User>,
) -> Result<&'static str, ServiceError> {
    ensure_any_authority(&details, &[&Role::GlobalAdmin])?;
    check_new_password(&data.password)?;

    match handles::insert_user(&state.pool, data).await {
        Ok(..) => Ok("Add User Success"),
        Err(e) => {
            error!("{e}");
            Err(ServiceError::InternalServerError)
        }
    }
}

// **Delete User**
///
/// ```BASH
/// curl -X GET 'http://127.0.0.1:8787/api/user/2' -H 'Content-Type: application/json' \
/// -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn remove_user(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    user: AuthUser,
    details: AuthDetails<Role>,
) -> Result<&'static str, ServiceError> {
    ensure_any_authority(&details, &[&Role::GlobalAdmin])?;

    // Only global admins delete users, so the one asking always stays:
    // NoAr never ends up without a global admin to manage the others.
    if user.id == id {
        return Err(ServiceError::Forbidden(
            "Your own user cannot be deleted".to_string(),
        ));
    }

    match handles::delete_user(&state.pool, id).await {
        Ok(_) => Ok("Delete user success"),
        Err(e) => {
            error!("{e}");
            Err(ServiceError::InternalServerError)
        }
    }
}

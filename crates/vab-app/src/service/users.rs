#![allow(unused_imports)]
use crate::admin::{RoleRow, UserRow};

use crate::input::NewUserInput;
use crate::{AppError, ErrorKind, auth};
use std::collections::HashMap;
use std::future::Future;
use time::Duration;
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::*;

#[macro_export]
macro_rules! users_ops {
    ($m:ident) => {
        $m! {
            UsersPort, UsersService;
            create_user(input: &NewUserInput) -> UserId = Users.CREATE;
            update_user(user: UserId, display_name: Option<&str>, active: Option<bool>, self_posting: Option<bool>, role_codes: Option<&[String]>) -> () = Users.EDIT;
            reset_password(user: UserId) -> String = Users.EDIT;
            list_users() -> Vec<UserRow> = Users.USE;
            list_roles() -> Vec<RoleRow> = Roles.USE;
            set_role_grants(role_code: &str, grants: &[(Function, Action)]) -> () = Roles.EDIT;
        }
    };
}

users_ops!(define_service);

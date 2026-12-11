pub struct CreateUser {
    pub email: String,
    pub fullname: String,
    pub password_hash: String,
}

pub struct UpdateUser {
    pub fullname: Option<String>,
    pub is_active: Option<bool>,
}

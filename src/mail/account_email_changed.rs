use laravel::mail::{Mailable, Message};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct AccountEmailChanged {
    pub user_name: String,
    pub old_email: String,
    pub new_email: String,
}

impl Mailable for AccountEmailChanged {
    fn build(&self) -> laravel::Result<Message> {
        Ok(Message::new()
            .subject("Your Workbine email address was changed")
            .text(format!(
                "Hello {},\n\nYour Workbine account email was changed from {} to {}.\nIf you did not make this change, please reset your password immediately.",
                self.user_name, self.old_email, self.new_email
            )))
    }
}

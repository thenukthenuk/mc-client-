//! The wardrobe and store (the player stands in the 3D room and tries things
//! on) and the friends panel

mod friends;
mod login;
mod page;

pub use friends::FriendsPanel;
pub use login::SolaceLogin;
pub use page::{Store, Wardrobe};

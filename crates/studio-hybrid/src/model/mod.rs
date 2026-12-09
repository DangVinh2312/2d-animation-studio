//! Kiểu dữ liệu runtime của chế độ hybrid, chia theo trách nhiệm.
//!
//! Mọi struct dùng JSON camelCase và `deny_unknown_fields`. Enum đơn giản dùng snake_case, trừ các
//! trạng thái kiểm (`CheckStatus`, `AgentStatus`) dùng `SCREAMING_SNAKE` như hợp đồng của bộ khởi động.
//! Enum có dữ liệu được gắn thẻ bằng trường `kind`.
//!
//! Tài liệu có phiên bản (`Take`, `Character`, `Prop`, `Drawing`, `Style`, `Asset`) tham chiếu
//! nhau bằng [`crate::ids::DocRef`] (`id@version`); manifest ghim chúng bằng [`crate::ids::Pin`].

macro_rules! model {
    ($(#[$m:meta])* pub struct $name:ident { $($body:tt)* }) => {
        #[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, ts_rs::TS)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        #[ts(export, export_to = "hybrid/")]
        $(#[$m])*
        pub struct $name { $($body)* }
    };
}

macro_rules! choice {
    ($(#[$m:meta])* $case:literal pub enum $name:ident { $($body:tt)* }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize, ts_rs::TS)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[serde(rename_all = $case)]
        #[ts(export, export_to = "hybrid/")]
        pub enum $name { $($body)* }
    };
}

// Enum có dữ liệu, gắn thẻ bằng `kind`. ts-rs chưa hiểu `deny_unknown_fields` trên enum (sẽ in cảnh
// báo), nên kiểu chính không mang thuộc tính đó; `Deserialize` được ủy quyền cho một enum bóng cùng
// hình dạng có `deny_unknown_fields`, nhờ vậy trường lạ trong từng biến thể vẫn bị từ chối.
//
// Trong enum bóng MỌI biến thể đều là struct, kể cả biến thể không dữ liệu (`World {}`): serde bỏ
// qua `deny_unknown_fields` ở biến thể unit của enum gắn thẻ trong, nên `{"kind":"world","x":1}`
// sẽ lọt nếu khai báo `World` trần.
macro_rules! tagged {
    (
        $(#[$m:meta])*
        pub enum $name:ident {
            $(
                $(#[$vm:meta])*
                $variant:ident $({ $($field:ident : $fty:ty),* $(,)? })?
            ),* $(,)?
        }
    ) => {
        $(#[$m])*
        #[derive(Debug, Clone, PartialEq, serde::Serialize, ts_rs::TS)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[cfg_attr(feature = "schema", schemars(deny_unknown_fields))]
        #[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
        #[ts(export, export_to = "hybrid/")]
        pub enum $name {
            $(
                $(#[$vm])*
                $variant $({ $($field: $fty),* })?
            ),*
        }

        const _: () = {
            #[derive(serde::Deserialize)]
            #[serde(
                tag = "kind",
                rename_all = "snake_case",
                rename_all_fields = "camelCase",
                deny_unknown_fields
            )]
            enum Shadow {
                $( $variant { $($($field: $fty),*)? } ),*
            }

            impl<'de> serde::Deserialize<'de> for $name {
                fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                    Ok(match <Shadow as serde::Deserialize>::deserialize(d)? {
                        $(
                            Shadow::$variant { $($($field),*)? } =>
                                $name::$variant $({ $($field),* })?
                        ),*
                    })
                }
            }
        };
    };
}

mod art;
mod asset;
mod character;
mod common;
mod drawing;
mod manifest;
mod patch;
mod prop;
mod revision;
mod shot;
mod story;
mod take;
pub mod track;
pub mod view;

pub use art::*;
pub use asset::*;
pub use character::*;
pub use common::*;
pub use drawing::*;
pub use manifest::*;
pub use patch::*;
pub use prop::*;
pub use revision::*;
pub use shot::*;
pub use story::*;
pub use take::*;

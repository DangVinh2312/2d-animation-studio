//! `StoryBeat`: mục tiêu, sự kiện và trạng thái trước/sau của một nhịp kể.
use crate::clock::TickRange;

choice!(
    /// Quan hệ trạng thái có cấu trúc để kiểm hệ quả giữa các nhịp.
    "snake_case" pub enum StateRelation {
        /// Chủ thể đang giữ vật.
        Holds,
        /// Vật nằm trên mặt đỡ.
        RestsOn,
        LooksAt,
        StandsAt,
        Faces,
    }
);

model!(
    /// Một mệnh đề trạng thái. `text` là lời mô tả; ba trường còn lại cho phép kiểm bằng máy.
    pub struct StateFact {
        pub text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub subject: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub relation: Option<StateRelation>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub object: Option<String>,
    }
);

impl StateFact {
    pub fn text(text: impl Into<String>) -> Self {
        StateFact {
            text: text.into(),
            subject: None,
            relation: None,
            object: None,
        }
    }

    pub fn structured(
        text: impl Into<String>,
        subject: impl Into<String>,
        relation: StateRelation,
        object: impl Into<String>,
    ) -> Self {
        StateFact {
            text: text.into(),
            subject: Some(subject.into()),
            relation: Some(relation),
            object: Some(object.into()),
        }
    }
}

model!(
    /// Một nhịp kể: ai muốn gì, điều gì xảy ra, thế giới đổi ra sao.
    pub struct StoryBeat {
        pub id: String,
        pub goal: String,
        /// ID diễn viên tham gia.
        #[serde(default)]
        pub actors: Vec<String>,
        /// Đoạn trên take, nếu đã gắn.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pub range: Option<TickRange>,
        /// ID các `TakeEvent` thuộc nhịp.
        #[serde(default)]
        pub events: Vec<String>,
        #[serde(default)]
        pub before: Vec<StateFact>,
        #[serde(default)]
        pub after: Vec<StateFact>,
    }
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beat_json_round_trip() {
        let beat = StoryBeat {
            id: "b1".into(),
            goal: "Minh nhận hộp khi tay đã rảnh".into(),
            actors: vec!["lan".into(), "minh".into()],
            range: None,
            events: vec![],
            before: vec![StateFact::structured(
                "Lan giữ hộp",
                "lan",
                StateRelation::Holds,
                "box",
            )],
            after: vec![StateFact::text("Sách trên bàn")],
        };
        let v = serde_json::to_value(&beat).unwrap();
        assert_eq!(v["before"][0]["relation"], "holds");
        assert!(v["after"][0].get("subject").is_none());
        assert_eq!(serde_json::from_value::<StoryBeat>(v).unwrap(), beat);
    }
}

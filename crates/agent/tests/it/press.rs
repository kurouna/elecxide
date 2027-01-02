use agent::Press;
use proptest::prelude::*;

fn any_press() -> impl Strategy<Value = Press> {
    prop_oneof![
        (any::<u64>(), ".{0,8}").prop_map(|(question, answer)| Press::Answer { question, answer }),
        any::<usize>().prop_map(Press::Fold),
        ("[a-z/\\\\あ\" ]{0,9}", prop::option::of(any::<usize>()))
            .prop_map(|(path, line)| Press::Open { path: path.into(), line }),
        ".{0,8}".prop_map(Press::SignIn),
        any::<u64>().prop_map(Press::Unqueue),
        Just(Press::StartAgain),
        ".{0,8}".prop_map(Press::Link),
    ]
}

proptest! {
    #[test]
    fn it_comes_back_from_its_link(press in any_press()) {
        prop_assert_eq!(Press::parse(&press.to_link()), Some(press));
    }

    #[test]
    fn other_text_is_not_pressed(text in "[^\\[]{0,20}") {
        prop_assert_eq!(Press::parse(&text), None);
    }
}

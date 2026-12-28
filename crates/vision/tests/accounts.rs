//! The list of accounts.

mod common;

use coc_game::Frame;
use coc_vision::pixels::resize;
use coc_vision::screens::accounts;

#[test]
fn finds_accounts_by_their_pictures() {
    let screens = common::root().join("data/screens");
    if !screens.join("accounts").exists() {
        return;
    }
    let read = |file: &str| accounts::read(&common::read(&screens.join(file)));
    let list = read("accounts/list.png");
    assert_eq!(list.len(), 3);
    // The same accounts at another time, and before the third was there.
    let before = [
        read("supercell-id/26-three-accounts.png"),
        read("supercell-id/24-quick-switch.png"),
    ];
    for (i, cards) in before.iter().enumerate() {
        for (j, card) in cards.iter().enumerate() {
            let all: Vec<_> = list
                .iter()
                .map(|c| accounts::differ(&c.picture, &card.picture))
                .collect();
            println!("{i} {j} {all:.3?}");
        }
    }
    assert_eq!(before[0].len(), 3);
    for (i, card) in list.iter().enumerate() {
        assert_eq!(accounts::find(&before[0], &card.picture), Some(i));
        // It isn't mistaken for another one if it's gone.
        let mut others = read("accounts/list.png");
        others.remove(i);
        assert_eq!(accounts::find(&others, &card.picture), None);
    }
    // On a device with another screen.
    let small = common::read(&screens.join("accounts/list.png"));
    for size in [(1920, 1080), (1600, 900), (2560, 1440)] {
        let pixels = resize::shrink(&small, (small.width, small.height), size);
        let there = accounts::read(&Frame::new(size.0, size.1, pixels));
        assert_eq!(there.len(), 3, "{size:?}");
        for (i, card) in there.iter().enumerate() {
            for (j, own) in before[0].iter().enumerate() {
                let similar = accounts::same(&own.picture, &card.picture);
                assert_eq!(similar, i == j, "{size:?} {i} {j}");
            }
        }
    }
    for other in [
        "accounts/settings.png",
        "bubbles/th3.png",
        "supercell-id/12-login-email.png",
    ] {
        assert!(read(other).is_empty(), "{other}");
    }
}

/// The game sizes the list by the screen's density, and shows it at the side on large ones.
#[test]
fn finds_them_with_every_density() {
    let screens = common::root().join("data/screens/accounts");
    if !screens.join("density").exists() {
        return;
    }
    let read = |file: &str| accounts::read(&common::read(&screens.join(file)));
    let usual = read("list.png");
    let names: Vec<_> = usual.iter().map(|c| accounts::name(&c.picture)).collect();
    for (file, who) in [
        ("density/1280x720-160.png", &[0, 1, 2][..]),
        ("density/1280x720-230.png", &[2]),
        ("density/1280x720-320.png", &[0, 1, 2]),
        ("density/1600x900-230.png", &[0, 1, 2]),
        ("density/1920x1080-280.png", &[0, 1, 2]),
    ] {
        let cards = read(file);
        assert_eq!(cards.len(), who.len(), "{file}");
        for (card, who) in cards.iter().zip(who) {
            for (i, own) in usual.iter().enumerate() {
                let differs = accounts::differ(&own.picture, &card.picture);
                println!("{file} {who} {i} {differs:.3}");
                // With some room to what still counts as the same, 0.2.
                assert!(if i == *who {
                    differs < 0.17
                } else {
                    differs > 0.3
                });
            }
            // Only the village's name is cut out, so it's about as long for its height.
            let shape = |name: &Frame| name.width as f64 / name.height as f64;
            let (name, own) = (accounts::name(&card.picture), &names[*who]);
            let off = shape(&name) / shape(own);
            assert!((0.75..1.25).contains(&off), "{file} {who} {off}");
        }
    }
}

#[test]
fn finds_the_button_to_switch() {
    let root = common::root();
    let Ok(font) = std::fs::read(root.join("data/assets/font/Supercell-Magic.ttf")) else {
        return;
    };
    let lettering = coc_vision::Lettering::new(font).unwrap();
    let open = |name: &str| common::read(&root.join(format!("data/screens/{name}.png")));
    let (x, y) = accounts::switch(&open("accounts/settings"), &lettering).unwrap();
    assert!(
        (x - 842.0).abs() < 8.0 && (y - 137.0).abs() < 8.0,
        "{x} {y}"
    );
    for other in ["accounts/list", "profile/top", "profile/claims"] {
        assert!(
            accounts::switch(&open(other), &lettering).is_none(),
            "{other}"
        );
    }
}

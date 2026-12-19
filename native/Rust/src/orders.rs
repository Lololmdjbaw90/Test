#[derive(Debug, PartialEq)]
pub struct OrderState {
    pub step: isize,
    pub active: bool,
    pub paid: bool,
    pub buyer_action: bool,
    pub seller_action: bool,
}

/// Interpret persisted status strings for presentation. Authorization and
/// payment changes still happen on the server.
pub fn sugar_order(raw: &str) -> OrderState {
    let step = match raw {
        "requested" => 0,
        "accepted" => 1,
        "paid" => 2,
        "in_progress" => 3,
        "delivered" | "refund_requested" => 4,
        "completed" => 5,
        _ => -1,
    };
    OrderState {
        step,
        active: (0..5).contains(&step),
        paid: step >= 2,
        buyer_action: matches!(raw, "accepted" | "delivered"),
        seller_action: matches!(raw, "requested" | "paid" | "in_progress"),
    }
}

#[derive(Clone, Copy)]
pub struct Listing {
    pub open: bool,
    pub price: f64,
    pub rating_sum: f64,
    pub reviews: isize,
}

pub fn sugar_shop_matches(shop: Listing, filter: u8) -> bool {
    match filter {
        0 => true,
        1 => shop.open,
        2 => (0.0..50.0).contains(&shop.price),
        3 => shop.reviews > 0 && shop.rating_sum.is_finite(),
        _ => false,
    }
}

pub fn sugar_shop_before(a: Listing, b: Listing, top: bool) -> bool {
    if !top {
        return a.open && !b.open;
    }
    let mean = |s: Listing| s.rating_sum / s.reviews.max(1) as f64;
    (mean(a), a.reviews) > (mean(b), b.reviews)
}

#[test]
fn order_lifecycle() {
    for (name, step, buyer, seller) in [
        ("requested", 0, false, true),
        ("accepted", 1, true, false),
        ("paid", 2, false, true),
        ("in_progress", 3, false, true),
        ("delivered", 4, true, false),
        ("completed", 5, false, false),
        ("refund_requested", 4, false, false),
        ("refunded", -1, false, false),
        ("cancelled", -1, false, false),
        ("declined", -1, false, false),
        ("unknown", -1, false, false),
    ] {
        let state = sugar_order(name);
        assert_eq!(
            (state.step, state.buyer_action, state.seller_action),
            (step, buyer, seller)
        );
        assert_eq!(
            state.paid,
            matches!(
                name,
                "paid" | "in_progress" | "delivered" | "completed" | "refund_requested"
            )
        );
        assert_eq!(
            state.active,
            matches!(
                name,
                "requested"
                    | "accepted"
                    | "paid"
                    | "in_progress"
                    | "delivered"
                    | "refund_requested"
            )
        );
    }
}

#[test]
fn shop_filters_and_ties() {
    let a = Listing {
        open: false,
        price: 49.99,
        rating_sum: 10.,
        reviews: 2,
    };
    let b = Listing {
        open: true,
        price: 50.,
        rating_sum: 5.,
        reviews: 1,
    };
    assert!(sugar_shop_matches(a, 2));
    assert!(!sugar_shop_matches(b, 2));
    assert!(!sugar_shop_matches(
        Listing {
            price: f64::NAN,
            ..a
        },
        2
    ));
    assert!(!sugar_shop_matches(Listing { reviews: 0, ..a }, 3));
    assert!(sugar_shop_before(a, b, true));
    assert!(sugar_shop_before(b, a, false));
    assert!(!sugar_shop_before(a, a, true));
}

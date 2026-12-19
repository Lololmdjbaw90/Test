use crate::moderation::{self as moderation, Gate, Kind};
use crate::{catalog::*, chat, demo, keychain, net, net::request, session};
use dispatch2::{DispatchQueue, DispatchTime};
use objc2::rc::Allocated;
use objc2::{
    define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool},
    sel, ClassType, MainThreadOnly,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSData, NSObjectProtocol, NSString, NSURL};
use objc2_ui_kit::*;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::time::{Duration, Instant};

const DB: &str =
    "https://firestore.googleapis.com/v1/projects/umikoworks-86333/databases/(default)/documents";
const ROSE: u32 = 0xb3285a;
const INK: u32 = 0x392239;
const MUTED: u32 = 0x71596b;
const PINK: u32 = 0xfce6ef;
const WHITE: u32 = 0xffffff;

#[derive(Default)]
struct State {
    window: Option<Retained<UIWindow>>,
    controller: Option<Retained<Root>>,
    canvas: Option<Retained<UIView>>,
    fields: Vec<Retained<UITextField>>,
    page: Page,
    profile: Value,
    email: String,
    token: String,
    items: Vec<Value>,
    status: String,
    search: String,
    filter: u8,
    generation: u64,
    theme: usize,
    width: f64,
    height: f64,
    images: Vec<(Retained<UIImageView>, String)>,
    refresh: String,
    expires: Option<Instant>,
    convs: Vec<chat::Conversation>,
    open_chat: Option<chat::Conversation>,
    chat_title: String,
    peer: Value,
    draft: String,
    uid: String,
    /// Slow mode, recent sends and strikes on this phone (moderation).
    guard: moderation::GuardState,
    ai_off_until: f64,
    /// A note above the messages, such as the support message.
    note: String,
    ticks: u64,
    /// Sample data only (launched with --preview): no network at all.
    preview: bool,
}
thread_local! {static STATE:RefCell<State>=RefCell::default();}

// UIKit constructs these classes on the main thread. The scene manifest
// disables multiple windows, so one scene owns the current screen state.
define_class!(
    #[unsafe(super=UIResponder)]
    #[thread_kind=MainThreadOnly]
    #[name = "SugerlyApplication"]
    struct App;
    unsafe impl NSObjectProtocol for App {}
    unsafe impl UIApplicationDelegate for App {}
);
define_class!(
 #[unsafe(super=UIResponder)]
 #[thread_kind=MainThreadOnly]
 #[name="SugerlyScene"]
 struct Scene;
 unsafe impl NSObjectProtocol for Scene {}
 unsafe impl UISceneDelegate for Scene {}
 impl Scene{
 #[unsafe(method(scene:willConnectToSession:options:))]
 fn connect(&self,scene:&UIScene,_session:&AnyObject,_options:&AnyObject){
 let Some(scene)=scene.downcast_ref::<UIWindowScene>() else{return;};
 let mtm=self.mtm();
 let window=UIWindow::initWithWindowScene(UIWindow::alloc(mtm),scene);
 let root:Retained<Root>=unsafe{msg_send![Root::class(),new]};
 window.setRootViewController(Some(&root));
 STATE.with_borrow_mut(|s|{s.window=Some(window.clone());s.controller=Some(root);});
 window.makeKeyAndVisible();
 draw();
 if !start_preview() {
 resume();
 }
 schedule_poll();
 }
 }
);
define_class!(
 #[unsafe(super=UIViewController)]
 #[thread_kind=MainThreadOnly]
 #[name="SugerlyRoot"]
 struct Root;
 unsafe impl NSObjectProtocol for Root {}
 impl Root{
 #[unsafe(method(viewDidLayoutSubviews))]
 fn layout(&self){
 unsafe{let _:()=msg_send![super(self),viewDidLayoutSubviews];}
 let Some(view)=self.view() else{return;}; let size=view.bounds().size;
 if STATE.with(|cell|cell.try_borrow().is_ok_and(|s|s.width!=size.width||s.height!=size.height)){draw();}
 }
 #[unsafe(method(tapped:))]
 fn tapped(&self,b:&UIButton){tap(b.tag());}
 }
);

#[no_mangle]
pub extern "C" fn sugerly_start(argc: i32, argv: std::ptr::NonNull<*mut std::ffi::c_char>) -> i32 {
    let _ = App::class();
    let _ = Scene::class();
    #[allow(deprecated)]
    unsafe {
        UIApplicationMain(argc, argv, None, Some(&ns("SugerlyApplication")))
    }
}
fn ns(s: &str) -> Retained<NSString> {
    NSString::from_str(s)
}
fn rect(x: f64, y: f64, w: f64, h: f64) -> CGRect {
    CGRect::new(CGPoint::new(x, y), CGSize::new(w.max(0.), h.max(0.)))
}
fn color(rgb: u32) -> Retained<UIColor> {
    UIColor::colorWithRed_green_blue_alpha(
        (rgb >> 16) as f64 / 255.,
        ((rgb >> 8) & 255) as f64 / 255.,
        (rgb & 255) as f64 / 255.,
        1.,
    )
}
fn surface(v: &UIView, bg: u32, r: f64) {
    v.setBackgroundColor(Some(&color(bg)));
    v.setClipsToBounds(true);
    // UIView.layer is a CALayer. Continuous corners match the native card style.
    unsafe {
        let layer: &AnyObject = msg_send![v, layer];
        let _: () = msg_send![layer,setCornerRadius:r];
        let _: () = msg_send![layer,setCornerCurve:&*ns("continuous")];
    }
}
fn panel(parent: &UIView, frame: CGRect, bg: u32, r: f64) -> Retained<UIView> {
    let v = UIView::initWithFrame(UIView::alloc(parent.mtm()), frame);
    surface(&v, bg, r);
    parent.addSubview(&v);
    v
}
fn label(parent: &UIView, frame: CGRect, title: &str, size: f64, ink: u32, bold: bool) {
    let v = UILabel::initWithFrame(UILabel::alloc(parent.mtm()), frame);
    v.setText(Some(&ns(title)));
    v.setNumberOfLines(0);
    let font = if bold {
        UIFont::boldSystemFontOfSize(size)
    } else {
        UIFont::systemFontOfSize(size)
    };
    unsafe {
        v.setTextColor(Some(&color(ink)));
        v.setFont(Some(&font));
    }
    parent.addSubview(&v);
}
fn button(
    parent: &UIView,
    root: &Root,
    frame: CGRect,
    title: &str,
    tag: isize,
    bg: u32,
    ink: u32,
) -> Retained<UIButton> {
    let b = UIButton::initWithFrame(UIButton::alloc(parent.mtm()), frame);
    surface(&b, bg, 15.);
    b.setTitle_forState(Some(&ns(title)), UIControlState::Normal);
    b.setTitleColor_forState(Some(&color(ink)), UIControlState::Normal);
    if let Some(t) = b.titleLabel() {
        unsafe {
            t.setFont(Some(&UIFont::boldSystemFontOfSize(14.)));
        }
        t.setAdjustsFontSizeToFitWidth(true);
    }
    b.setTag(tag);
    unsafe {
        b.addTarget_action_forControlEvents(
            Some(root),
            sel!(tapped:),
            UIControlEvents::TouchUpInside,
        );
    }
    parent.addSubview(&b);
    b
}
fn image(parent: &UIView, frame: CGRect, asset: &str) -> Retained<UIImageView> {
    let v = UIImageView::initWithFrame(UIImageView::alloc(parent.mtm()), frame);
    v.setContentMode(UIViewContentMode::ScaleAspectFit);
    if !asset.is_empty() {
        v.setImage(UIImage::imageNamed(&ns(asset)).as_deref());
    }
    parent.addSubview(&v);
    v
}
fn input(parent: &UIView, frame: CGRect, hint: &str, secure: bool) -> Retained<UITextField> {
    let f = UITextField::initWithFrame(UITextField::alloc(parent.mtm()), frame);
    f.setPlaceholder(Some(&ns(hint)));
    f.setTextColor(Some(&color(INK)));
    unsafe {
        let _: () = msg_send![&*f,setSecureTextEntry:Bool::new(secure)];
        let _: () = msg_send![&*f,setAutocapitalizationType:0isize];
        let _: () = msg_send![&*f,setAutocorrectionType:1isize];
        let _: () = msg_send![&*f,setBorderStyle:3isize];
    }
    parent.addSubview(&f);
    f
}
fn draw() {
    let requests = STATE.with_borrow_mut(|s| {
        let root = s.controller.as_ref()?.clone();
        let view = root.view()?;
        let bounds = view.bounds();
        let safe = view.safeAreaInsets();
        let (w, h) = (bounds.size.width, bounds.size.height);
        if w < 1. || h < 1. {
            return None;
        }
        s.width = w;
        s.height = h;
        if let Some(old) = s.canvas.take() {
            old.removeFromSuperview();
        }
        s.fields.clear();
        s.images.clear();
        let canvas = panel(&view, bounds, 0xfff6fa, 0.);
        s.canvas = Some(canvas.clone());
        let accent = s.accent();
        let inset = (w - 770.).max(0.) / 2. + safe.left.max(safe.right) + 16.;
        let width = w - 2. * inset;
        let top = safe.top + 5.;
        let signed = !s.profile.is_null();
        let bottom = h - safe.bottom - if signed { 72. } else { 0. };
        let scroll = UIScrollView::initWithFrame(
            UIScrollView::alloc(root.mtm()),
            rect(0., top, w, bottom - top),
        );
        scroll.setContentInsetAdjustmentBehavior(UIScrollViewContentInsetAdjustmentBehavior::Never);
        canvas.addSubview(&scroll);
        let page = s.page;
        let mut y = 8.;
        if !signed {
            let width = width.min(408.);
            let x = (w - width) / 2.;
            image(&scroll, rect(x, 16., width, 66.), "Logo-rose");
            image(&scroll, rect(x, 98., width, 84.), "MimiRose");
            label(
                &scroll,
                rect(x, 196., width, 38.),
                "Welcome back",
                28.,
                INK,
                true,
            );
            label(
                &scroll,
                rect(x, 239., width, 28.),
                "Sign in to Sugerly",
                16.,
                MUTED,
                false,
            );
            let email = input(&scroll, rect(x, 280., width, 48.), "Email", false);
            email.setText(Some(&ns(&s.email)));
            let password = input(&scroll, rect(x, 342., width, 48.), "Password", true);
            s.fields = vec![email, password];
            button(
                &scroll,
                &root,
                rect(x, 408., width, 50.),
                "Sign in",
                10,
                accent,
                WHITE,
            );
            label(
                &scroll,
                rect(x, 467., width, 56.),
                &s.status,
                14.,
                MUTED,
                false,
            );
            y = 750.;
        } else {
            image(&scroll, rect(inset, y, 110., 40.), "Logo-rose");
            button(
                &scroll,
                &root,
                rect(inset + width - 100., y, 100., 44.),
                match page {
                    Page::Settings => "Home",
                    Page::Thread => "Chats",
                    _ => "Settings",
                },
                if page == Page::Thread { 18 } else { 11 },
                WHITE,
                accent,
            );
            y += 58.;
            label(
                &scroll,
                rect(inset, y, width - 84., 42.),
                if page == Page::Thread {
                    &s.chat_title
                } else {
                    page.title()
                },
                if width < 340. { 25. } else { 30. },
                INK,
                true,
            );
            if page != Page::Settings {
                button(
                    &scroll,
                    &root,
                    rect(inset + width - 80., y, 80., 44.),
                    "Refresh",
                    12,
                    WHITE,
                    accent,
                );
            }
            y += 54.;
            if page == Page::Home {
                let hero = panel(&scroll, rect(inset, y, width, 128.), PINK, 25.);
                let xp = s.profile["xp"].as_i64().unwrap_or(0) as isize;
                let p = crate::sugar_progress(xp);
                let name = text(&s.profile, "display_name");
                label(
                    &hero,
                    rect(18., 12., width - 123., 36.),
                    if name.is_empty() { "Hello!" } else { name },
                    23.,
                    INK,
                    true,
                );
                image(&hero, rect(width - 96., 9., 78., 76.), "MimiRose");
                label(
                    &hero,
                    rect(18., 52., width - 123., 25.),
                    &format!("Level {}   ·   {} XP", p.index + 1, xp),
                    15.,
                    accent,
                    true,
                );
                panel(&hero, rect(18., 94., width - 36., 8.), WHITE, 4.);
                panel(
                    &hero,
                    rect(18., 94., (width - 36.) * p.fraction, 8.),
                    accent,
                    4.,
                );
                y += 143.;
                let half = (width - 12.) / 2.;
                button(
                    &scroll,
                    &root,
                    rect(inset, y, half, 52.),
                    "Music",
                    13,
                    accent,
                    WHITE,
                );
                button(
                    &scroll,
                    &root,
                    rect(inset + half + 12., y, half, 52.),
                    "Commissions",
                    14,
                    WHITE,
                    accent,
                );
                y += 72.;
                label(
                    &scroll,
                    rect(inset, y, width, 32.),
                    "Community picks",
                    21.,
                    INK,
                    true,
                );
                y += 43.;
            }
            if page == Page::Settings {
                label(
                    &scroll,
                    rect(inset, y, width, 30.),
                    "Accent colour",
                    18.,
                    INK,
                    true,
                );
                y += 40.;
                for (i, (title, colour)) in ACCENTS.iter().enumerate() {
                    button(
                        &scroll,
                        &root,
                        rect(inset, y, width, 48.),
                        &format!("{}{}", title, if accent == *colour { "   ✓" } else { "" }),
                        40 + i as isize,
                        *colour,
                        WHITE,
                    );
                    y += 58.;
                }
                label(
                    &scroll,
                    rect(inset, y, width, 32.),
                    &s.email,
                    15.,
                    MUTED,
                    false,
                );
                y += 46.;
                button(
                    &scroll,
                    &root,
                    rect(inset, y, width, 48.),
                    "Sign out",
                    15,
                    WHITE,
                    accent,
                );
                y += 60.;
            } else {
                if page == Page::Shops || page == Page::Orders {
                    button(
                        &scroll,
                        &root,
                        rect(inset, y, width, 44.),
                        if page == Page::Shops {
                            "My orders"
                        } else {
                            "Explore shops"
                        },
                        16,
                        WHITE,
                        accent,
                    );
                    y += 55.;
                }
                if page == Page::Shops {
                    for (i, title) in ["All", "Open", "Under 50", "Top rated"].iter().enumerate() {
                        let active = i == s.filter as usize;
                        button(
                            &scroll,
                            &root,
                            rect(inset + i as f64 * width / 4., y, width / 4. - 4., 44.),
                            title,
                            20 + i as isize,
                            if active { accent } else { WHITE },
                            if active { WHITE } else { INK },
                        );
                    }
                    y += 55.;
                }
                if !matches!(page, Page::Home | Page::Orders | Page::Chat | Page::Thread) {
                    let f = input(
                        &scroll,
                        rect(inset, y, width - 86., 44.),
                        "Search loaded items",
                        false,
                    );
                    f.setText(Some(&ns(&s.search)));
                    s.fields.push(f);
                    button(
                        &scroll,
                        &root,
                        rect(inset + width - 78., y, 78., 44.),
                        "Search",
                        17,
                        accent,
                        WHITE,
                    );
                    y += 57.;
                }
                if page == Page::Chat {
                    y = chat_list(s, &scroll, &root, inset, width, y, accent);
                } else if page == Page::Thread {
                    y = chat_room(s, &scroll, &root, inset, width, y, accent);
                } else {
                    let shown = visible(&s.items, page, s.filter, &s.search);
                    if shown.is_empty() {
                        label(
                            &scroll,
                            rect(inset, y, width, 64.),
                            if s.status.is_empty() {
                                "No results"
                            } else {
                                &s.status
                            },
                            16.,
                            MUTED,
                            false,
                        );
                        y += 80.;
                    }
                    for i in shown {
                        let v = &s.items[i];
                        let author = ["artist_display_name", "user_display_name", "group_name"]
                            .iter()
                            .map(|k| text(v, k))
                            .find(|x| !x.is_empty())
                            .unwrap_or("Sugerly");
                        let title = ["title", "caption", "commission_title"]
                            .iter()
                            .map(|k| text(v, k))
                            .find(|x| !x.is_empty())
                            .unwrap_or(author);
                        let mut detail = text(v, "description").to_string();
                        let mut media = text(v, "image_url");
                        let mut playable = false;
                        match page {
                            Page::Music => {
                                detail = format!("{}   ·   {}", author, text(v, "genre"));
                                media = text(v, "cover_url");
                                playable = true;
                            }
                            Page::Reels => {
                                detail = author.to_string();
                                media = text(v, "cover_url");
                                playable = allowed_media(text(v, "media_url"))
                                    && text(v, "kind") != "photos";
                            }
                            Page::Chat => detail = text(v, "content").to_owned(),
                            Page::Shops => {
                                let shop = listing(v);
                                let price = if shop.price.is_finite() {
                                    format!(
                                        "From {:.2} {}",
                                        shop.price,
                                        text(v, "currency").to_uppercase()
                                    )
                                } else {
                                    "Ask for pricing".into()
                                };
                                detail = format!(
                                    "{author}   ·   {} \n{price}\n{detail}",
                                    if shop.open { "Open" } else { "Closed" }
                                );
                                media = strings(v, "samples").next().unwrap_or("");
                            }
                            Page::Orders => {
                                let st = crate::orders::sugar_order(text(v, "status"));
                                detail = format!(
                                    "{}   ·   {}{}",
                                    author,
                                    text(v, "status").replace('_', " "),
                                    if st.buyer_action {
                                        "   ·   Your turn"
                                    } else {
                                        ""
                                    }
                                );
                            }
                            _ => {
                                if title != author {
                                    detail = format!("{author}\n{detail}");
                                }
                            }
                        }
                        let has_image = allowed_media(media);
                        let img_h = if has_image {
                            if page == Page::Music {
                                124.
                            } else {
                                (width * 0.68).min(330.)
                            }
                        } else {
                            0.
                        };
                        let text_h = if detail.is_empty() {
                            0.
                        } else if page == Page::Music {
                            32.
                        } else {
                            80.
                        };
                        let height = img_h + text_h + 66. + if playable { 52. } else { 0. };
                        let card = panel(&scroll, rect(inset, y, width, height), WHITE, 22.);
                        if has_image {
                            let cover = image(&card, rect(0., 0., width, img_h), "");
                            cover.setBackgroundColor(Some(&color(PINK)));
                            s.images.push((cover, media.to_string()));
                        }
                        label(
                            &card,
                            rect(16., img_h + 8., width - 32., 42.),
                            title,
                            17.,
                            INK,
                            true,
                        );
                        label(
                            &card,
                            rect(16., img_h + 51., width - 32., text_h),
                            &detail,
                            15.,
                            MUTED,
                            false,
                        );
                        if playable {
                            button(
                                &card,
                                &root,
                                rect(15., height - 57., width - 30., 44.),
                                "Play",
                                100 + i as isize,
                                accent,
                                WHITE,
                            );
                        }
                        y += height + 14.;
                    }
                }
            }
            let dock = panel(
                &canvas,
                rect(inset - 4., bottom + 4., width + 8., 60.),
                WHITE,
                22.,
            );
            let slot = (width + 8.) / 5.;
            for (i, t) in TABS.iter().enumerate() {
                let active = page == *t
                    || (*t == Page::Chat && page == Page::Thread)
                    || (*t == Page::Home && !TABS.contains(&page) && page != Page::Thread);
                let left = i as f64 * slot;
                let shade = if active { accent } else { MUTED };
                let b = button(
                    &dock,
                    &root,
                    rect(left, 0., slot, 60.),
                    "",
                    i as isize,
                    WHITE,
                    shade,
                );
                let symbol = [
                    "house",
                    "person.2",
                    "paintpalette",
                    "play.rectangle",
                    "bubble.left.and.bubble.right",
                ][i];
                let icon = image(&b, rect((slot - 22.) / 2., 11., 22., 22.), "");
                icon.setImage(
                    UIImage::systemImageNamed(&ns(&format!(
                        "{}{}",
                        symbol,
                        if active { ".fill" } else { "" }
                    )))
                    .as_deref(),
                );
                unsafe {
                    icon.setTintColor(Some(&color(shade)));
                    let _: () = msg_send![&*b,setAccessibilityLabel:&*ns(t.title())];
                }
                let name = UILabel::initWithFrame(
                    UILabel::alloc(root.mtm()),
                    rect(1., 35., slot - 2., 18.),
                );
                name.setText(Some(&ns(t.title())));
                name.setAdjustsFontSizeToFitWidth(true);
                unsafe {
                    name.setTextColor(Some(&color(shade)));
                    name.setFont(Some(&UIFont::boldSystemFontOfSize(if slot > 100. {
                        13.
                    } else {
                        11.
                    })));
                    let _: () = msg_send![&*name,setTextAlignment:1isize];
                }
                b.addSubview(&name);
                if active {
                    panel(&b, rect((slot - 22.) / 2., 4., 22., 3.), shade, 1.5)
                        .setUserInteractionEnabled(false);
                }
            }
        }
        scroll.setContentSize(CGSize::new(w, y + 28.));
        Some((
            s.generation,
            s.images
                .iter()
                .map(|(_, url)| url.clone())
                .collect::<Vec<_>>(),
        ))
    });
    if let Some((generation, urls)) = requests {
        for (idx, url) in urls.into_iter().enumerate() {
            let expected = url.clone();
            request(&url, "", None, move |res| {
                if let Ok(data) = res {
                    STATE.with_borrow(|s| {
                        if generation != s.generation {
                            return;
                        }
                        if let Some((view, path)) = s.images.get(idx) {
                            if path == &expected {
                                view.setImage(
                                    UIImage::imageWithData(&NSData::with_bytes(&data)).as_deref(),
                                );
                            }
                        }
                    });
                }
            });
        }
    }
}
const ACCENTS: [(&str, u32); 5] = [
    ("Rose", ROSE),
    ("Lavender", 0x7451ba),
    ("Mint", 0x16745d),
    ("Peach", 0xb44227),
    ("Sky", 0x2466ad),
];
impl State {
    fn accent(&self) -> u32 {
        ACCENTS[self.theme].1
    }
    fn field(&self, i: usize) -> String {
        self.fields
            .get(i)
            .and_then(|f| f.text())
            .map(|x| x.to_string())
            .unwrap_or_default()
    }
}
fn current(id: u64) -> bool {
    STATE.with_borrow(|s| s.generation == id)
}
fn error(id: u64, msg: &str) {
    if current(id) {
        STATE.with_borrow_mut(|s| {
            s.status = msg.into();
            if s.profile.is_null() {
                s.token.clear();
            }
        });
        draw();
    }
}
fn json_of(res: Result<Vec<u8>, u16>) -> Option<Value> {
    res.ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
}
fn auth() {
    let (id, email, password) = STATE.with_borrow_mut(|s| {
        s.generation += 1;
        s.email = s.field(0).trim().to_lowercase();
        s.status = "Signing in…".into();
        (s.generation, s.email.clone(), s.field(1))
    });
    if email.is_empty() || password.is_empty() {
        error(id, "Enter your email and password.");
        return;
    }
    draw();
    let url = concat!(
        "https://identitytoolkit.googleapis.com/v1/accounts:signInWithPassword?key=",
        env!("SUGERLY_FIREBASE_API_KEY")
    );
    request(
        url,
        "",
        Some(json!({"email":email,"password":password,"returnSecureToken":true})),
        move |res| {
            if !current(id) {
                return;
            }
            let Some(data) = json_of(res) else {
                error(id, "Could not sign in. Check your connection and account.");
                return;
            };
            let Some(tokens) = session::parse(&data) else {
                error(id, "Invalid sign-in response.");
                return;
            };
            signed_in(id, tokens, Some(text(&data, "email").to_lowercase()));
        },
    );
}
/// Store the tokens, then load the account and open Home.
fn signed_in(id: u64, tokens: session::Tokens, email: Option<String>) {
    keychain::set(Some(&tokens.refresh));
    STATE.with_borrow_mut(|s| {
        s.token = tokens.id_token.clone();
        s.refresh = tokens.refresh.clone();
        s.expires = Some(Instant::now() + Duration::from_secs_f64(tokens.lifetime));
        if let Some(email) = email.filter(|e| !e.is_empty()) {
            s.email = email;
        }
    });
    let uid = tokens.uid;
    STATE.with_borrow_mut(|s| s.uid = uid.clone());
    request(
        &format!("{DB}/User/{uid}"),
        &tokens.id_token,
        None,
        move |res| {
            if !current(id) {
                return;
            }
            let Some(mut profile) = json_of(res).and_then(|doc| fields(&doc)) else {
                error(id, "Could not load this account.");
                return;
            };
            if profile["banned"] == true {
                keychain::set(None);
                STATE.with_borrow_mut(|s| s.refresh.clear());
                error(id, "This account is restricted.");
                return;
            }
            STATE.with_borrow_mut(|s| {
                if s.email.is_empty() {
                    s.email = text(&profile, "email").to_lowercase();
                }
                profile["email"] = s.email.clone().into();
                s.profile = profile;
                s.guard = load_guard(&s.email);
            });
            load(Page::Home);
        },
    );
}
/// Exchange the refresh token for a new ID token. A 400 means the token was
/// revoked (password change, account removed): forget it.
fn renew(refresh: String, done: impl Fn(Option<session::Tokens>) + Send + Sync + 'static) {
    let url = concat!(
        "https://securetoken.googleapis.com/v1/token?key=",
        env!("SUGERLY_FIREBASE_API_KEY")
    );
    request(url, "", Some(session::refresh_body(&refresh)), move |res| {
        if matches!(res, Err(400)) {
            keychain::set(None);
            STATE.with_borrow_mut(|s| s.refresh.clear());
        }
        done(json_of(res).as_ref().and_then(session::parse));
    });
}
/// On launch: sign back in with the saved refresh token, if there is one.
fn resume() {
    let Some(refresh) = keychain::get() else {
        return;
    };
    let id = STATE.with_borrow_mut(|s| {
        s.generation += 1;
        s.status = "Signing in…".into();
        s.generation
    });
    draw();
    renew(refresh, move |tokens| {
        if !current(id) {
            return;
        }
        match tokens {
            Some(t) => signed_in(id, t, None),
            None => error(id, "Please sign in again."),
        }
    });
}
/// Run `f` with an ID token that is still good, renewing it first if needed.
fn with_token(f: impl Fn(String) + Send + Sync + 'static) {
    let (token, refresh) = STATE.with_borrow(|s| {
        let fresh = s.expires.is_some_and(|at| Instant::now() < at);
        (fresh.then(|| s.token.clone()), s.refresh.clone())
    });
    if let Some(token) = token {
        return f(token);
    }
    if refresh.is_empty() {
        return logout("Session expired. Sign in again.");
    }
    renew(refresh, move |tokens| match tokens {
        Some(t) => {
            keychain::set(Some(&t.refresh));
            STATE.with_borrow_mut(|s| {
                s.token = t.id_token.clone();
                s.refresh = t.refresh.clone();
                s.expires = Some(Instant::now() + Duration::from_secs_f64(t.lifetime));
            });
            f(t.id_token);
        }
        None => logout("Session expired. Sign in again."),
    });
}
fn load(page: Page) {
    let (id, body) = STATE.with_borrow_mut(|s| {
        s.generation += 1;
        if s.page != page {
            s.filter = 0;
            s.search.clear();
        }
        s.page = page;
        s.items.clear();
        s.status = "Loading…".into();
        let body = if page == Page::Thread {
            s.open_chat
                .as_ref()
                .map(|c| chat::thread_query(&c.id, &s.email))
        } else {
            page.query(&s.email)
        };
        (s.generation, body)
    });
    draw();
    if STATE.with_borrow(|s| s.preview) {
        STATE.with_borrow_mut(|s| {
            s.items = demo::items(page);
            match page {
                Page::Chat => s.convs = chat::conversations(&s.items, &s.email),
                Page::Thread => {
                    let conv = s
                        .open_chat
                        .as_ref()
                        .map(|c| c.id.clone())
                        .unwrap_or_default();
                    s.items = chat::thread(&s.items, &conv, &s.email);
                }
                Page::Settings => s.items.clear(),
                _ => (),
            }
            s.status.clear();
        });
        draw();
        return;
    }
    let Some(body) = body else {
        return;
    };
    with_token(move |token| {
        if !current(id) {
            return;
        }
        request(
            &format!("{DB}:runQuery"),
            &token,
            Some(body.clone()),
            move |res| {
                if !current(id) {
                    return;
                }
                if matches!(res, Err(401)) {
                    logout("Session expired. Sign in again.");
                    return;
                }
                let Some(response) = json_of(res).filter(Value::is_array) else {
                    error(id, "Could not load this page. Tap Refresh to retry.");
                    return;
                };
                STATE.with_borrow_mut(|s| {
                    s.items = rows(s, page, &response);
                    if page == Page::Chat {
                        s.convs = chat::conversations(&s.items, &s.email);
                    }
                    s.status.clear();
                });
                draw();
                if page == Page::Thread {
                    mark_read();
                }
            },
        );
    });
}
fn logout(message: &str) {
    keychain::set(None);
    STATE.with_borrow_mut(|s| {
        s.generation += 1;
        s.token.clear();
        s.refresh.clear();
        s.expires = None;
        s.profile = Value::Null;
        s.items.clear();
        s.convs.clear();
        s.open_chat = None;
        s.peer = Value::Null;
        s.draft.clear();
        s.note.clear();
        s.uid.clear();
        s.guard = Default::default();
        s.search.clear();
        s.page = Page::Home;
        s.filter = 0;
        s.status = message.into();
    });
    draw();
}

// MARK: Chat

fn open_chat(i: usize) {
    let Some(peer) = STATE.with_borrow_mut(|s| {
        let conv = s.convs.get(i)?.clone();
        s.chat_title = conv.title(&s.items, &s.email);
        s.peer = Value::Null;
        s.draft.clear();
        let peer = conv.peer(&s.email).map(str::to_string);
        s.open_chat = Some(conv);
        Some(peer)
    }) else {
        return;
    };
    load(Page::Thread);
    if STATE.with_borrow(|s| s.preview) {
        STATE.with_borrow_mut(|s| s.peer = demo::peer());
        draw();
        return;
    }
    // Groups have no request rules. For a DM, fetch the other person so the
    // block / request checks can run before anything is sent.
    let Some(email) = peer else {
        return;
    };
    let chat_id = STATE.with_borrow(|s| s.open_chat.as_ref().map(|c| c.id.clone()));
    with_token(move |token| {
        let email = email.clone();
        let chat_id = chat_id.clone();
        request(
            &format!("{DB}:runQuery"),
            &token,
            Some(chat::person_query(&email)),
            move |res| {
                let found = json_of(res).and_then(|rows| {
                    rows.as_array()?
                        .iter()
                        .find_map(|row| fields(&row["document"]))
                });
                let still_open = STATE.with_borrow_mut(|s| {
                    let open = s.open_chat.as_ref().map(|c| c.id.clone()) == chat_id;
                    if open {
                        s.peer = found.clone().unwrap_or_else(|| json!({ "email": email }));
                    }
                    open
                });
                if still_open {
                    draw();
                }
            },
        );
    });
}
fn chat_rule(s: &State) -> Option<chat::DmState> {
    let conv = s.open_chat.as_ref()?;
    if conv.is_group {
        return Some(chat::DmState::Open);
    }
    if s.peer.is_null() {
        return None;
    }
    Some(chat::dm_state(&s.profile, &s.peer, &s.items))
}
/// `--preview <page>` (home, chat, thread, music, shops, …): open that
/// screen with sample data, signed in as a made-up account.
fn start_preview() -> bool {
    let args: Vec<String> = std::env::args().collect();
    let Some(page) = args
        .iter()
        .position(|a| a == "--preview")
        .and_then(|i| args.get(i + 1))
        .and_then(|name| demo::page(name))
    else {
        return false;
    };
    STATE.with_borrow_mut(|s| {
        s.preview = true;
        s.profile = demo::profile();
        s.email = demo::ME.into();
        s.token = "preview".into();
        s.expires = Some(Instant::now() + Duration::from_secs(86_400 * 365));
        s.convs = chat::conversations(&demo::items(Page::Chat), demo::ME);
        if page == Page::Thread {
            let all = demo::items(Page::Chat);
            s.open_chat = s.convs.first().cloned();
            s.chat_title = s
                .open_chat
                .as_ref()
                .map(|c| c.title(&all, demo::ME))
                .unwrap_or_default();
            s.peer = demo::peer();
        }
    });
    load(page);
    true
}

fn unix_now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0., |d| d.as_secs_f64())
}

/// The rows a page shows, from a runQuery answer.
fn rows(s: &State, page: Page, response: &Value) -> Vec<Value> {
    let items = results(page, response, &s.profile, &s.email);
    if page != Page::Thread {
        return items;
    }
    let conv = s.open_chat.as_ref().map(|c| c.id.as_str()).unwrap_or("");
    chat::thread(&items, conv, &s.email)
}

// MARK: Moderation (TextGuard in the Swift app)

fn guard_key(email: &str) -> Retained<NSString> {
    ns(&format!("sugerly.mod.{}", email.to_lowercase()))
}
fn load_guard(email: &str) -> moderation::GuardState {
    // NSUserDefaults is thread safe; the key is per account.
    let saved: Option<Retained<NSString>> = unsafe {
        let d: Retained<AnyObject> = msg_send![objc2::class!(NSUserDefaults), standardUserDefaults];
        msg_send![&*d, stringForKey: &*guard_key(email)]
    };
    saved
        .and_then(|v| serde_json::from_str::<Value>(&v.to_string()).ok())
        .map(|v| moderation::GuardState::from_json(&v))
        .unwrap_or_default()
}
fn save_guard() {
    STATE.with_borrow(|s| {
        if s.email.is_empty() {
            return;
        }
        let json = ns(&s.guard.to_json().to_string());
        unsafe {
            let d: Retained<AnyObject> =
                msg_send![objc2::class!(NSUserDefaults), standardUserDefaults];
            let _: () = msg_send![&*d, setObject: &*json, forKey: &*guard_key(&s.email)];
        }
    });
}

#[link(name = "NaturalLanguage", kind = "framework")]
extern "C" {
    static NLTagSchemeSentimentScore: &'static NSString;
}
/// The system's on-device sentiment score for the text, -1 ... 1.
fn sentiment(text: &str) -> Option<f64> {
    const PARAGRAPH: isize = 2; // NLTokenUnitParagraph
    unsafe {
        let schemes: Retained<AnyObject> =
            msg_send![objc2::class!(NSArray), arrayWithObject: NLTagSchemeSentimentScore];
        let alloc: Allocated<AnyObject> = msg_send![objc2::class!(NLTagger), alloc];
        let tagger: Option<Retained<AnyObject>> = msg_send![alloc, initWithTagSchemes: &*schemes];
        let tagger = tagger?;
        let _: () = msg_send![&*tagger, setString: &*ns(text)];
        let tag: Option<Retained<NSString>> = msg_send![
            &*tagger,
            tagAtIndex: 0usize,
            unit: PARAGRAPH,
            scheme: NLTagSchemeSentimentScore,
            tokenRange: std::ptr::null_mut::<objc2_foundation::NSRange>()
        ];
        tag?.to_string().parse().ok()
    }
}

/// Raise the account's strike count (and mute) so it follows the person
/// to other devices.
fn report_strike(points: u32, until: f64) {
    let Some((uid, patch)) = STATE.with_borrow_mut(|s| {
        if s.uid.is_empty() || points == 0 {
            return None;
        }
        let patch = moderation::strike_patch(&s.profile, points, until);
        for (k, v) in patch.as_object()? {
            s.profile[k] = v.clone();
        }
        Some((s.uid.clone(), patch))
    }) else {
        return;
    };
    update(&format!("User/{uid}"), patch, |_| ());
}

/// Change only the given fields of a document (Firestore PATCH with an
/// update mask), like FS.update in the Swift app.
fn update(path: &str, fields: Value, done: impl Fn(bool) + Send + Sync + 'static) {
    if STATE.with_borrow(|s| s.preview) {
        return;
    }
    let Some(object) = fields.as_object() else {
        return;
    };
    let mask: Vec<String> = object
        .keys()
        .map(|k| format!("updateMask.fieldPaths={k}"))
        .collect();
    let url = format!("{DB}/{path}?{}&currentDocument.exists=true", mask.join("&"));
    let body = json!({ "fields": chat::encode_fields(object) });
    let done = std::sync::Arc::new(done);
    with_token(move |token| {
        let done = done.clone();
        let auth = [("Authorization", format!("Bearer {token}"))];
        net::send("PATCH", &url, &auth, Some(body.clone()), 25., move |res| {
            done(res.is_ok())
        });
    });
}

/// Ask Gemini (Firebase AI Logic) for a second opinion. None when it isn't
/// reachable: the on-device filter decides then.
fn ai_review(
    text: &str,
    kind: Kind,
    signals: &[String],
    done: impl Fn(Option<Value>) + Send + Sync + 'static,
) {
    if STATE.with_borrow(|s| s.preview || unix_now() < s.ai_off_until) {
        return done(None);
    }
    let body = moderation::ai_body(text, kind, signals);
    let done: std::sync::Arc<dyn Fn(Option<Value>) + Send + Sync> = std::sync::Arc::new(done);
    with_token(move |token| ai_try(0, body.clone(), token, done.clone()));
}
fn ai_try(
    i: usize,
    body: Value,
    token: String,
    done: std::sync::Arc<dyn Fn(Option<Value>) + Send + Sync>,
) {
    let Some(model) = moderation::AI_MODELS.get(i) else {
        return done(None);
    };
    let project = DB.split('/').nth(5).unwrap_or("");
    let url = format!("https://firebasevertexai.googleapis.com/v1beta/projects/{project}/models/{model}:generateContent");
    let headers = [
        (
            "x-goog-api-key",
            env!("SUGERLY_FIREBASE_API_KEY").to_string(),
        ),
        ("Authorization", format!("Firebase {token}")),
    ];
    let retry = (body.clone(), token);
    net::send(
        "POST",
        &url,
        &headers,
        Some(body),
        5.,
        move |res| match res {
            // Model retired: try the next one.
            Err(404) => ai_try(i + 1, retry.0.clone(), retry.1.clone(), done.clone()),
            Err(status) => {
                // Offline or slow: try again in 2 min. Not switched on: 10 min.
                let pause = if status == 0 { 120. } else { 600. };
                STATE.with_borrow_mut(|s| s.ai_off_until = unix_now() + pause);
                done(None)
            }
            Ok(bytes) => done(
                serde_json::from_slice::<Value>(&bytes)
                    .ok()
                    .as_ref()
                    .and_then(moderation::ai_verdict),
            ),
        },
    );
}

fn stopped(id: u64, message: &str, strike: u32, until: f64) {
    save_guard();
    report_strike(strike, until);
    error(id, message);
}

fn send() {
    let job = STATE.with_borrow_mut(|s| {
        s.draft = s.field(0);
        s.note.clear();
        if !chat_rule(s)?.can_send() {
            return None;
        }
        let conv = s.open_chat.clone()?;
        let message = chat::new_message(&conv, &s.profile, &s.draft, &chat::now_iso())?;
        let writer = moderation::Writer::from_profile(&s.profile);
        Some((s.generation, message, s.draft.clone(), writer))
    });
    let Some((id, message, words, writer)) = job else {
        return;
    };
    let words = words.trim().to_string();
    let outcome = STATE.with_borrow_mut(|s| {
        moderation::gate(
            &mut s.guard,
            &[&words],
            Kind::Message,
            &writer,
            unix_now(),
            true,
            &sentiment,
        )
    });
    save_guard();
    match outcome {
        Gate::Stop {
            message: why,
            strike,
            until,
        } => stopped(id, &why, strike, until),
        Gate::Go { support } => post(id, message, support),
        Gate::Ask {
            simple,
            signals,
            support,
        } => {
            STATE.with_borrow_mut(|s| s.status = "Checking…".into());
            draw();
            let message = message.clone();
            ai_review(&words, Kind::Message, &signals, move |verdict| {
                if !current(id) {
                    return;
                }
                let decided = STATE.with_borrow_mut(|s| {
                    let now = unix_now();
                    moderation::after_ai(
                        &mut s.guard,
                        Kind::Message,
                        &simple,
                        support,
                        verdict.as_ref(),
                        now,
                        true,
                    )
                });
                save_guard();
                match decided {
                    Gate::Stop {
                        message: why,
                        strike,
                        until,
                    } => stopped(id, &why, strike, until),
                    Gate::Go { support } => post(id, message.clone(), support),
                    Gate::Ask { .. } => error(id, "Couldn't check that message. Try again."),
                }
            });
        }
    }
}
fn post(id: u64, message: Value, support: bool) {
    if STATE.with_borrow(|s| s.preview) {
        // Preview: show it in the chat without saving it anywhere.
        STATE.with_borrow_mut(|s| {
            let mut m = message;
            m["id"] = format!("preview-{}", s.items.len()).into();
            s.items.push(m);
            s.draft.clear();
            s.status.clear();
            if support {
                s.note = moderation::reason("support").into();
            }
        });
        return draw();
    }
    STATE.with_borrow_mut(|s| s.status = "Sending…".into());
    draw();
    let body = json!({ "fields": chat::encode_fields(message.as_object().unwrap()) });
    with_token(move |token| {
        request(
            &format!("{DB}/DirectMessage"),
            &token,
            Some(body.clone()),
            move |res| {
                if !current(id) {
                    return;
                }
                if res.is_ok() {
                    STATE.with_borrow_mut(|s| {
                        s.draft.clear();
                        if support {
                            s.note = moderation::reason("support").into();
                        }
                    });
                    load(Page::Thread);
                } else {
                    // That try doesn't count, so sending again isn't "Slow down!".
                    STATE.with_borrow_mut(|s| s.guard.forget(Kind::Message));
                    save_guard();
                    error(id, "Couldn't send. Check your connection and try again.");
                }
            },
        );
    });
}

// MARK: Read receipts and live updates

/// Mark other people's messages in the open chat as read by me.
fn mark_read() {
    let todo = STATE.with_borrow_mut(|s| {
        let me = s.email.clone();
        let now = chat::now_iso();
        let mut out = Vec::new();
        for m in s.items.iter_mut() {
            let id = text(m, "id").to_string();
            let mine = text(m, "user_email").eq_ignore_ascii_case(&me);
            let seen = strings(m, "read_by").any(|r| r.eq_ignore_ascii_case(&me));
            if id.is_empty() || mine || seen || text(m, "type") == "call" || out.len() >= 20 {
                continue;
            }
            let mut readers: Vec<Value> = strings(m, "read_by")
                .map(|r| r.to_lowercase().into())
                .collect();
            readers.push(me.clone().into());
            m["read_by"] = Value::Array(readers.clone());
            out.push((id, json!({ "read_by": readers, "updated_date": now })));
        }
        out
    });
    for (id, fields) in todo {
        update(&format!("DirectMessage/{id}"), fields, |_| ());
    }
}

/// Every 3 seconds: refresh the open chat quietly (and the chat list every
/// 15 seconds), redrawing only when something changed.
fn schedule_poll() {
    if let Ok(when) = DispatchTime::try_from(Duration::from_secs(3)) {
        let _ = DispatchQueue::main().after(when, || {
            poll();
            schedule_poll();
        });
    }
}
fn poll() {
    let job = STATE.with_borrow_mut(|s| {
        s.ticks += 1;
        // Statuses that end in "…" mean a load or send is still running.
        if s.preview || s.profile.is_null() || s.status.ends_with('…') {
            return None;
        }
        let body = match s.page {
            Page::Thread => chat::thread_query(&s.open_chat.as_ref()?.id, &s.email),
            Page::Chat if s.ticks % 5 == 0 => s.page.query(&s.email)?,
            _ => return None,
        };
        Some((s.generation, s.page, body))
    });
    let Some((id, page, body)) = job else {
        return;
    };
    with_token(move |token| {
        request(
            &format!("{DB}:runQuery"),
            &token,
            Some(body.clone()),
            move |res| {
                let Some(response) = json_of(res).filter(Value::is_array) else {
                    return;
                };
                let changed = STATE.with_borrow_mut(|s| {
                    if s.generation != id || s.page != page || s.status.ends_with('…') {
                        return None;
                    }
                    let fresh = rows(s, page, &response);
                    if fresh == s.items {
                        return Some(false);
                    }
                    // Keep what's being typed, and the keyboard, across the redraw.
                    let typing = s.fields.first().is_some_and(|f| f.isFirstResponder());
                    if page == Page::Thread {
                        s.draft = s.field(0);
                    }
                    s.items = fresh;
                    if page == Page::Chat {
                        s.convs = chat::conversations(&s.items, &s.email);
                    }
                    Some(typing)
                });
                let Some(typing) = changed else {
                    return;
                };
                if page == Page::Thread {
                    mark_read();
                }
                draw();
                if typing {
                    STATE.with_borrow(|s| {
                        if let Some(f) = s.fields.first() {
                            f.becomeFirstResponder();
                        }
                    });
                }
            },
        );
    });
}
fn chat_list(
    s: &mut State,
    scroll: &UIView,
    root: &Root,
    inset: f64,
    width: f64,
    mut y: f64,
    accent: u32,
) -> f64 {
    if s.convs.is_empty() {
        let note = if s.status.is_empty() {
            "No chats yet"
        } else {
            &s.status
        };
        label(scroll, rect(inset, y, width, 64.), note, 16., MUTED, false);
        return y + 80.;
    }
    for (i, c) in s.convs.iter().enumerate().take(100) {
        let card = button(
            scroll,
            root,
            rect(inset, y, width, 78.),
            "",
            200 + i as isize,
            WHITE,
            INK,
        );
        let title = c.title(&s.items, &s.email);
        let last = &s.items[c.last];
        let mine = text(last, "user_email").eq_ignore_ascii_case(&s.email);
        let preview = format!("{}{}", if mine { "You: " } else { "" }, chat::preview(last));
        let right = if c.unread > 0 { 52. } else { 16. };
        label(
            &card,
            rect(16., 10., width - 16. - right, 26.),
            &title,
            17.,
            INK,
            true,
        );
        label(
            &card,
            rect(16., 38., width - 16. - right, 30.),
            &preview,
            14.,
            MUTED,
            false,
        );
        if c.unread > 0 {
            let badge = panel(&card, rect(width - 44., 26., 28., 26.), accent, 13.);
            badge.setUserInteractionEnabled(false);
            label(
                &badge,
                rect(0., 0., 28., 26.),
                &c.unread.min(99).to_string(),
                13.,
                WHITE,
                true,
            );
            centre_last_label(&badge);
        }
        y += 90.;
    }
    y
}
fn centre_last_label(parent: &UIView) {
    if let Some(v) = parent.subviews().lastObject() {
        unsafe {
            let _: () = msg_send![&*v, setTextAlignment: 1isize];
        }
    }
}
fn chat_room(
    s: &mut State,
    scroll: &UIView,
    root: &Root,
    inset: f64,
    width: f64,
    mut y: f64,
    accent: u32,
) -> f64 {
    // The composer sits above the messages (newest first) so the keyboard
    // never covers it.
    let rule = chat_rule(s);
    let notice = match rule {
        None => "Loading…",
        Some(r) => r.notice(),
    };
    if rule.is_some_and(chat::DmState::can_send) {
        let f = input(scroll, rect(inset, y, width - 86., 46.), "Message", false);
        f.setText(Some(&ns(&s.draft)));
        s.fields.push(f);
        button(
            scroll,
            root,
            rect(inset + width - 78., y, 78., 46.),
            "Send",
            19,
            accent,
            WHITE,
        );
        y += 56.;
    }
    if !notice.is_empty() {
        label(
            scroll,
            rect(inset, y, width, 40.),
            notice,
            14.,
            MUTED,
            false,
        );
        y += 46.;
    }
    if !s.note.is_empty() {
        let h = measure(scroll, &s.note, 14., width - 28.).height + 20.;
        let card = panel(scroll, rect(inset, y, width, h), PINK, 16.);
        label(
            &card,
            rect(14., 10., width - 28., h - 20.),
            &s.note,
            14.,
            INK,
            false,
        );
        y += h + 10.;
    }
    if s.items.is_empty() {
        let note = if s.status.is_empty() {
            "No messages yet"
        } else {
            &s.status
        };
        label(scroll, rect(inset, y, width, 40.), note, 15., MUTED, false);
        return y + 50.;
    }
    if !s.status.is_empty() {
        label(
            scroll,
            rect(inset, y, width, 30.),
            &s.status,
            14.,
            MUTED,
            false,
        );
        y += 36.;
    }
    let max = (width * 0.78).min(520.);
    for m in s.items.iter().rev() {
        let mine = text(m, "user_email").eq_ignore_ascii_case(&s.email);
        let words = chat::preview(m);
        let size = measure(scroll, &words, 16., max - 28.);
        let w = (size.width + 28.).clamp(60., max);
        let h = size.height + 20.;
        let x = if mine { inset + width - w } else { inset };
        let bubble = panel(
            scroll,
            rect(x, y, w, h),
            if mine { accent } else { WHITE },
            18.,
        );
        label(
            &bubble,
            rect(14., 10., w - 28., size.height),
            &words,
            16.,
            if mine { WHITE } else { INK },
            false,
        );
        y += h + 8.;
    }
    y
}
fn measure(parent: &UIView, words: &str, size: f64, width: f64) -> CGSize {
    let l = UILabel::initWithFrame(UILabel::alloc(parent.mtm()), rect(0., 0., width, 0.));
    l.setText(Some(&ns(words)));
    l.setNumberOfLines(0);
    unsafe {
        l.setFont(Some(&UIFont::systemFontOfSize(size)));
    }
    let fit = l.sizeThatFits(CGSize::new(width, f64::MAX));
    CGSize::new(fit.width.min(width).ceil(), fit.height.ceil())
}
fn tap(tag: isize) {
    let page = STATE.with_borrow(|s| s.page);
    match tag {
        0..=4 => load(TABS[tag as usize]),
        10 => auth(),
        11 => load(if page == Page::Settings {
            Page::Home
        } else {
            Page::Settings
        }),
        12 => load(page),
        13 => load(Page::Music),
        14 => load(Page::Shops),
        15 => logout(""),
        16 => load(if page == Page::Orders {
            Page::Shops
        } else {
            Page::Orders
        }),
        17 => {
            STATE.with_borrow_mut(|s| s.search = s.field(0));
            draw();
        }
        18 => load(Page::Chat),
        19 => send(),
        20..=23 => {
            STATE.with_borrow_mut(|s| s.filter = (tag - 20) as u8);
            draw();
        }
        40..=44 => {
            STATE.with_borrow_mut(|s| s.theme = (tag - 40) as usize);
            draw();
        }
        100..=199 => play((tag - 100) as usize),
        200.. => open_chat((tag - 200) as usize),
        _ => (),
    }
}

#[link(name = "AVKit", kind = "framework")]
#[link(name = "AVFoundation", kind = "framework")]
extern "C" {}
fn play(idx: usize) {
    let selection = STATE.with_borrow(|s| {
        let v = s.items.get(idx)?;
        let url = text(
            v,
            if s.page == Page::Music {
                "music_url"
            } else {
                "media_url"
            },
        );
        if !allowed_media(url) {
            return None;
        }
        Some((s.controller.clone()?, NSURL::URLWithString(&ns(url))?))
    });
    let Some((root, url)) = selection else {
        return;
    };
    // Main-thread AVKit presentation. The controller retains its player.
    unsafe {
        let player: Retained<AnyObject> = msg_send![objc2::class!(AVPlayer),playerWithURL:&*url];
        let controller: Retained<UIViewController> =
            msg_send![objc2::class!(AVPlayerViewController), new];
        let _: () = msg_send![&*controller,setPlayer:&*player];
        let _: () = msg_send![&*root,presentViewController:&*controller,animated:Bool::YES,completion:std::ptr::null::<AnyObject>()];
        let _: () = msg_send![&*player, play];
    }
}

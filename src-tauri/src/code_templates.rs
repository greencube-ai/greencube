//! The scaffold library behind the Code tab's "create" mode. Two axes that
//! multiply together instead of one flat list: a **blueprint** (the page or
//! app's structure — a SaaS landing page vs. a todo app vs. a pricing page
//! all have genuinely different sections) and a **theme** (the visual
//! language — color palette, type, radius, shadow — expressed purely as CSS
//! variables). Every blueprint is built from the same shared component CSS
//! (`BASE_STYLES`) — navbar, buttons, cards, grids, forms, pricing tables —
//! so swapping either axis never produces something broken or inconsistent,
//! it just produces a different, equally coherent starting point.
//!
//! That's the actual point of having this many: with ~30 blueprints and ~10
//! themes, that's ~300 distinct, professional-looking starting points, and
//! picking one is a keyword lookup, not generation. The model's real job
//! shrinks to what it's actually good at fast — swapping placeholder
//! headings, copy, numbers, and labels for content that matches the
//! request — instead of inventing layout and CSS from a blank page, which is
//! where small local models wander and produce inconsistent results.

/// One visual language, expressed as CSS custom properties consumed by
/// `BASE_STYLES` and every blueprint body. Adding a theme never requires
/// touching a single blueprint.
pub struct Theme {
    pub id: &'static str,
    pub label: &'static str,
    keywords: &'static [&'static str],
    vars: &'static str,
}

pub const THEMES: &[Theme] = &[
    Theme {
        id: "minimal-light",
        label: "Minimal Light",
        keywords: &["minimal", "clean look", "simple design", "light mode", "plain"],
        vars: "--bg:#faf8f5;--surface:#ffffff;--surface-2:#f3f0ea;--ink:#1c1b19;--ink-soft:#5b574f;--ink-faint:#8c8779;--accent:#3b6e52;--accent-ink:#ffffff;--accent-soft:#e4efe7;--border:#e6e1d8;--radius:10px;--radius-lg:18px;--shadow:0 1px 3px rgba(0,0,0,.06);--font-heading:Georgia,'Times New Roman',serif;--font-body:system-ui,-apple-system,sans-serif;",
    },
    Theme {
        id: "midnight-dark",
        label: "Midnight Dark",
        keywords: &["dark mode", "dark theme", "night", "midnight", "black background"],
        vars: "--bg:#0f1115;--surface:#171a21;--surface-2:#1d212a;--ink:#e9ecf1;--ink-soft:#a7adba;--ink-faint:#6b7280;--accent:#6ea8fe;--accent-ink:#0f1115;--accent-soft:#1c2a3d;--border:#252a33;--radius:10px;--radius-lg:18px;--shadow:0 4px 16px rgba(0,0,0,.4);--font-heading:system-ui,-apple-system,sans-serif;--font-body:system-ui,-apple-system,sans-serif;",
    },
    Theme {
        id: "corporate-blue",
        label: "Corporate Blue",
        keywords: &["corporate", "professional look", "business", "enterprise", "b2b"],
        vars: "--bg:#f5f7fb;--surface:#ffffff;--surface-2:#eef1f8;--ink:#1a2233;--ink-soft:#4b5875;--ink-faint:#8993a8;--accent:#2456d6;--accent-ink:#ffffff;--accent-soft:#e2eafc;--border:#dbe2ee;--radius:8px;--radius-lg:14px;--shadow:0 1px 4px rgba(20,40,90,.08);--font-heading:'Segoe UI',system-ui,sans-serif;--font-body:'Segoe UI',system-ui,sans-serif;",
    },
    Theme {
        id: "playful-pastel",
        label: "Playful Pastel",
        keywords: &["playful", "fun and colorful", "pastel", "cute", "kids", "for children"],
        vars: "--bg:#fff8fb;--surface:#ffffff;--surface-2:#fff1f7;--ink:#3a2a3d;--ink-soft:#7a5f7e;--ink-faint:#b79db8;--accent:#ff6fa5;--accent-ink:#ffffff;--accent-soft:#ffe1ee;--border:#f6d9e6;--radius:18px;--radius-lg:26px;--shadow:0 4px 14px rgba(255,111,165,.18);--font-heading:'Trebuchet MS',system-ui,sans-serif;--font-body:system-ui,-apple-system,sans-serif;",
    },
    Theme {
        id: "warm-editorial",
        label: "Warm Editorial",
        keywords: &["editorial", "warm and cozy", "magazine", "cozy"],
        vars: "--bg:#fbf3e7;--surface:#fffaf1;--surface-2:#f6e9d6;--ink:#33261a;--ink-soft:#6b543f;--ink-faint:#a08b74;--accent:#b5502f;--accent-ink:#fffaf1;--accent-soft:#f4dfce;--border:#ecd9c3;--radius:6px;--radius-lg:10px;--shadow:0 2px 6px rgba(80,50,20,.08);--font-heading:Georgia,serif;--font-body:Georgia,serif;",
    },
    Theme {
        id: "luxury-gold",
        label: "Luxury Gold",
        keywords: &["luxury", "elegant", "premium", "gold accents", "high-end", "upscale"],
        vars: "--bg:#0c0c0d;--surface:#161615;--surface-2:#1d1c19;--ink:#f1ead9;--ink-soft:#c8bda2;--ink-faint:#8a8172;--accent:#d4af6a;--accent-ink:#0c0c0d;--accent-soft:#2a2318;--border:#2b2b28;--radius:2px;--radius-lg:2px;--shadow:0 6px 24px rgba(0,0,0,.5);--font-heading:Georgia,serif;--font-body:system-ui,-apple-system,sans-serif;",
    },
    Theme {
        id: "neon-cyberpunk",
        label: "Neon Cyberpunk",
        keywords: &["neon", "cyberpunk", "futuristic", "glow", "synthwave", "sci-fi"],
        vars: "--bg:#0a0014;--surface:#150826;--surface-2:#1c0d33;--ink:#eafcff;--ink-soft:#9be8ff;--ink-faint:#6d5b8f;--accent:#ff2fd0;--accent-ink:#0a0014;--accent-soft:#2a0f3d;--border:#3a1f57;--radius:4px;--radius-lg:4px;--shadow:0 0 24px rgba(255,47,208,.35);--font-heading:'Courier New',monospace;--font-body:system-ui,-apple-system,sans-serif;",
    },
    Theme {
        id: "nature-earthy",
        label: "Nature Earthy",
        keywords: &["nature", "earthy", "organic", "eco", "sustainable", "green brand"],
        vars: "--bg:#f4f2e9;--surface:#ffffff;--surface-2:#eae6d6;--ink:#2c3625;--ink-soft:#586b46;--ink-faint:#8a9a76;--accent:#5c7a3c;--accent-ink:#ffffff;--accent-soft:#e3ead6;--border:#dde3cf;--radius:14px;--radius-lg:22px;--shadow:0 2px 8px rgba(60,80,30,.08);--font-heading:Georgia,serif;--font-body:system-ui,-apple-system,sans-serif;",
    },
    Theme {
        id: "brutalist-mono",
        label: "Brutalist Mono",
        keywords: &["brutalist", "monochrome", "black and white", "raw", "terminal style"],
        vars: "--bg:#ffffff;--surface:#ffffff;--surface-2:#eeeeee;--ink:#000000;--ink-soft:#333333;--ink-faint:#777777;--accent:#000000;--accent-ink:#ffffff;--accent-soft:#eeeeee;--border:#000000;--radius:0px;--radius-lg:0px;--shadow:none;--font-heading:'Courier New',monospace;--font-body:'Courier New',monospace;",
    },
    Theme {
        id: "soft-gradient",
        label: "Soft Gradient",
        keywords: &["gradient", "purple brand", "modern startup", "vibrant"],
        vars: "--bg:#f3f0ff;--surface:#ffffff;--surface-2:#ece5ff;--ink:#241b3b;--ink-soft:#5c4d80;--ink-faint:#9c8ec2;--accent:#7c5cff;--accent-ink:#ffffff;--accent-soft:#eae4ff;--border:#e4defb;--radius:16px;--radius-lg:24px;--shadow:0 6px 20px rgba(124,92,255,.15);--font-heading:system-ui,-apple-system,sans-serif;--font-body:system-ui,-apple-system,sans-serif;",
    },
];

/// Picks a theme from explicit style words in the prompt ("dark mode",
/// "playful", "luxury"...). When nothing matches, falls back to a hash of
/// the prompt text rather than always the same theme — so two unrelated
/// requests with no style opinion still land on different, varied looks,
/// while the SAME prompt always reproduces the SAME theme (useful for
/// re-running a request and for tests).
pub fn find_theme(prompt_lower: &str) -> &'static Theme {
    for theme in THEMES {
        if theme.keywords.iter().any(|k| prompt_lower.contains(k)) {
            return theme;
        }
    }
    let hash = prompt_lower.bytes().fold(5381u64, |acc, b| {
        acc.wrapping_mul(33).wrapping_add(b as u64)
    });
    &THEMES[(hash as usize) % THEMES.len()]
}

/// One shared component system every blueprint composes from — this is what
/// keeps hundreds of blueprint x theme combinations looking like one
/// coherent design system rather than hundreds of unrelated snippets. Colors
/// and type all come from the theme's CSS variables; nothing here is
/// hard-coded.
// Deliberately lean: this whole block goes into the prompt on EVERY create
// request as part of the reference scaffold, and small local models often
// run with a tight context window (2048 tokens is common on modest
// hardware) that has to fit the scaffold, the instructions, the task, AND
// the model's own output. A first version of this that included every
// component class the blueprint library uses ran to ~1800 tokens on its
// own — enough to blow the whole budget before generation could even start.
// Only the classes nearly every blueprint actually uses live here; anything
// more specific (sidebars, tables, pricing cards, accordions, avatars,
// stats, tabs, list rows, split heroes, footer grids) lives in the
// `extra_css` of the specific blueprints that use it, so most generations
// never pay for CSS they don't need.
pub const BASE_STYLES: &str = "*{box-sizing:border-box}html,body{margin:0;font-family:var(--font-body);background:var(--bg);color:var(--ink);line-height:1.55}h1,h2,h3{font-family:var(--font-heading);line-height:1.2;margin:0 0 .6rem}p{margin:0 0 1rem}a{color:var(--accent);text-decoration:none}.container{max-width:1120px;margin:0 auto;padding:0 1.5rem}.navbar{display:flex;align-items:center;justify-content:space-between;padding:1rem 1.5rem;border-bottom:1px solid var(--border)}.navbar .logo{font-weight:700;font-family:var(--font-heading)}.navbar nav{display:flex;gap:1.5rem;align-items:center}.navbar nav a{color:var(--ink-soft);font-size:.9rem}.btn{display:inline-flex;align-items:center;justify-content:center;gap:.5rem;padding:.65rem 1.25rem;border-radius:var(--radius);font-size:.9rem;font-weight:600;cursor:pointer;border:1px solid transparent;white-space:nowrap}.btn-primary{background:var(--accent);color:var(--accent-ink)}.btn-outline{background:transparent;color:var(--ink);border-color:var(--border)}.btn-block{width:100%}.btn-sm{padding:.45rem .9rem;font-size:.8rem}.section{padding:4rem 0}.section-sm{padding:2rem 0}.section-alt{background:var(--surface)}.text-center{text-align:center}.eyebrow{text-transform:uppercase;font-size:.75rem;color:var(--accent);font-weight:700;margin-bottom:.5rem;display:inline-block}.lede{color:var(--ink-soft);font-size:1.05rem;max-width:640px}.mx-auto{margin-left:auto;margin-right:auto}.grid-2{display:grid;grid-template-columns:repeat(auto-fit,minmax(260px,1fr));gap:1.5rem}.grid-3{display:grid;grid-template-columns:repeat(auto-fit,minmax(220px,1fr));gap:1.5rem}.card{background:var(--surface);border:1px solid var(--border);border-radius:var(--radius);padding:1.5rem;box-shadow:var(--shadow)}.badge{display:inline-block;padding:.2rem .6rem;border-radius:999px;background:var(--accent-soft);color:var(--accent);font-size:.75rem;font-weight:600}.hero{padding:5rem 0 4rem;text-align:center}.hero h1{font-size:clamp(2rem,5vw,3.25rem);margin-bottom:1rem}.hero-actions{display:flex;gap:.75rem;justify-content:center;margin-top:1.5rem;flex-wrap:wrap}.footer{border-top:1px solid var(--border);padding:2.5rem 0;color:var(--ink-faint);font-size:.85rem}input,textarea,select{width:100%;padding:.65rem .85rem;border-radius:var(--radius);border:1px solid var(--border);background:var(--bg);color:var(--ink);font-size:.9rem;font-family:inherit}textarea{resize:vertical;min-height:90px}.muted{color:var(--ink-faint);font-size:.85rem}";

/// Small, focused CSS chunks for classes only a handful of blueprints use —
/// concatenated into a blueprint's `extra_css` so the token cost is only
/// paid by the blueprints that actually need them. Kept minified for the
/// same context-budget reason as `BASE_STYLES`.
const CSS_HERO_SPLIT: &str = ".hero-split{display:grid;grid-template-columns:1.1fr 1fr;gap:3rem;align-items:center;padding:4rem 0;text-align:left}";
const CSS_STAT: &str = ".stat{text-align:center}.stat .num{font-size:2rem;font-weight:800;font-family:var(--font-heading)}.stat .label{color:var(--ink-faint);font-size:.85rem}";
const CSS_TABLE: &str = "table{width:100%;border-collapse:collapse}th,td{text-align:left;padding:.75rem;border-bottom:1px solid var(--border);font-size:.9rem}th{color:var(--ink-soft);font-weight:600;font-size:.8rem;text-transform:uppercase}";
const CSS_PRICING_CARD: &str = ".pricing-card{text-align:center}.pricing-card .price{font-size:2.25rem;font-weight:800;margin:.5rem 0;font-family:var(--font-heading)}.pricing-card .price span{font-size:.9rem;font-weight:400;color:var(--ink-faint)}.pricing-card ul{list-style:none;padding:0;margin:1.25rem 0;text-align:left}.pricing-card li{padding:.4rem 0;color:var(--ink-soft);font-size:.9rem}.pricing-card.featured{border-color:var(--accent);box-shadow:0 0 0 2px var(--accent-soft)}";
const CSS_AVATAR: &str = ".avatar{width:40px;height:40px;border-radius:50%;background:var(--accent-soft);display:inline-flex;align-items:center;justify-content:center;font-weight:700;color:var(--accent);flex-shrink:0}";
const CSS_SIDEBAR_SHELL: &str = ".sidebar{width:220px;flex-shrink:0;border-right:1px solid var(--border);padding:1.5rem 1rem}.sidebar a{display:block;padding:.5rem .75rem;border-radius:var(--radius);color:var(--ink-soft);font-size:.9rem;margin-bottom:.15rem}.sidebar a.active{background:var(--accent-soft);color:var(--accent);font-weight:600}.app-shell{display:flex;min-height:100vh}.app-main{flex:1;padding:2rem;min-width:0}";
const CSS_TABS: &str = ".tabs{display:flex;gap:.5rem;border-bottom:1px solid var(--border);margin-bottom:1.5rem}.tab{padding:.6rem 1rem;font-size:.85rem;color:var(--ink-soft);cursor:pointer;border-bottom:2px solid transparent}.tab.active{color:var(--accent);border-bottom-color:var(--accent)}";
const CSS_LIST_ROW: &str = ".list-row{display:flex;align-items:center;justify-content:space-between;padding:.85rem 0;border-bottom:1px solid var(--border);gap:1rem}.list-row:last-child{border-bottom:none}";
const CSS_FORM_GROUP: &str = ".form-group{margin-bottom:1rem;text-align:left}.form-group label{display:block;font-size:.85rem;margin-bottom:.35rem;color:var(--ink-soft)}";
const CSS_ACCORDION: &str = ".accordion{border:1px solid var(--border);border-radius:var(--radius);overflow:hidden}.accordion details{border-bottom:1px solid var(--border)}.accordion details:last-child{border-bottom:none}.accordion summary{padding:1rem 1.25rem;cursor:pointer;font-weight:600;list-style:none}.accordion summary::-webkit-details-marker{display:none}.accordion .accordion-body{padding:0 1.25rem 1.25rem;color:var(--ink-soft);font-size:.9rem}";

/// One page or app structure — the HTML that goes inside `<body>`, composed
/// from `BASE_STYLES`' shared classes. `extra_css` and `script` are for the
/// rare cases a blueprint genuinely needs something the shared system
/// doesn't cover (a kanban column layout, a calculator keypad grid, actual
/// interactivity) — most blueprints leave both empty.
pub struct Blueprint {
    pub id: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    pub default_filename: &'static str,
    keywords: &'static [&'static str],
    body: &'static str,
    extra_css: &'static [&'static str],
    script: &'static str,
    pub extra_rules: &'static str,
}

pub fn find_blueprint(id: Option<&str>) -> Option<&'static Blueprint> {
    let id = id?;
    BLUEPRINTS.iter().find(|b| b.id == id)
}

/// First keyword match wins — order in `BLUEPRINTS` matters: specific
/// blueprints (todo-app, calculator-app...) are listed before the generic
/// catch-alls (generic-webpage, generic-app, generic-sidebar) at the end, the
/// same precedence rule the rest of this app already uses for classifying
/// what someone's asking for.
pub fn detect_blueprint(prompt_lower: &str) -> Option<&'static Blueprint> {
    BLUEPRINTS
        .iter()
        .find(|b| b.keywords.iter().any(|k| prompt_lower.contains(k)))
}

/// Signals that the request is clearly for something OTHER than a web page
/// — a script, a config file, a data file, prose. Deliberately short: this
/// only needs to catch the unambiguous cases, since the cost of a false
/// negative (treating a genuine non-webpage request as a webpage) is much
/// higher than a false positive here just falling through to `detect_blueprint`
/// as normal.
fn looks_like_non_webpage_request(prompt_lower: &str) -> bool {
    const SIGNALS: &[&str] = &[
        "python",
        ".py",
        "powershell",
        "bash script",
        "shell script",
        ".sh",
        "yaml config",
        ".yaml",
        ".yml",
        "config file",
        "dockerfile",
        "makefile",
        ".gitignore",
        "readme",
        ".csv",
        "regex",
        "sql query",
        "algorithm",
        "rust",
        "golang",
        "c++",
        "c#",
        "java class",
        "batch file",
        ".bat",
    ];
    SIGNALS.iter().any(|s| prompt_lower.contains(s))
}

/// The "even if not triggered" fallback: `detect_blueprint` alone only
/// covers prompts that happen to use one of ~250 curated keywords, and no
/// keyword list can cover everything anyone might type ("a page for my
/// barbershop" matches nothing above). Rather than leave those to freeform,
/// unscaffolded generation — slower, less consistent, and the exact failure
/// mode that produces sprawling, sometimes-truncated pages on small local
/// models — this defaults to the generic webpage blueprint for anything
/// that isn't clearly asking for something else entirely. The point of the
/// whole blueprint library is a professional, consistent starting point;
/// "no keyword matched" shouldn't be the thing that opts a request out of
/// it.
pub fn detect_blueprint_or_default(prompt_lower: &str) -> Option<&'static Blueprint> {
    if let Some(blueprint) = detect_blueprint(prompt_lower) {
        return Some(blueprint);
    }
    if looks_like_non_webpage_request(prompt_lower) {
        return None;
    }
    find_blueprint(Some("generic-webpage"))
}

/// Renders a blueprint with a theme into the full HTML document string
/// handed to the model as its reference structure.
pub fn render_scaffold(blueprint: &Blueprint, theme: &Theme) -> String {
    let script_tag = if blueprint.script.is_empty() {
        String::new()
    } else {
        format!("\n<script>\n{}\n</script>", blueprint.script)
    };
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>Page title</title>\n<style>\n:root {{\n{vars}\n}}\n{base}\n{extra_css}\n</style>\n</head>\n<body>\n{body}{script_tag}\n</body>\n</html>",
        vars = theme.vars,
        base = BASE_STYLES,
        extra_css = blueprint.extra_css.concat(),
        body = blueprint.body,
        script_tag = script_tag,
    )
}

pub const BLUEPRINTS: &[Blueprint] = &[
    Blueprint {
        id: "saas-landing",
        label: "SaaS Landing Page",
        hint: "Navbar, hero, logos, features, pricing teaser, testimonial, CTA, footer",
        default_filename: "landing-page.html",
        keywords: &["saas", "startup landing", "product landing", "landing page", "website for my"],
        body: r##"<header class="navbar"><div class="logo">Brand</div><nav><a href="#features">Features</a><a href="#pricing">Pricing</a><a class="btn btn-primary btn-sm" href="#">Get started</a></nav></header>
<section class="hero container">
  <span class="eyebrow">Now in beta</span>
  <h1>A headline that states the product's core promise</h1>
  <p class="lede mx-auto">One or two sentences explaining who this is for and why it matters.</p>
  <div class="hero-actions"><a class="btn btn-primary" href="#">Start free trial</a><a class="btn btn-outline" href="#">Watch demo</a></div>
</section>
<section id="features" class="section section-alt">
  <div class="container">
    <h2 class="text-center">Everything you need, built in</h2>
    <div class="grid-3" style="margin-top:2rem">
      <div class="card"><h3>First feature</h3><p class="muted">Why it's useful.</p></div>
      <div class="card"><h3>Second feature</h3><p class="muted">Why it's useful.</p></div>
      <div class="card"><h3>Third feature</h3><p class="muted">Why it's useful.</p></div>
    </div>
  </div>
</section>
<section id="pricing" class="section container text-center"><h2>Plans from $0/mo</h2><p class="lede mx-auto">Free to start, upgrade any time.</p><a class="btn btn-primary" href="#">See pricing</a></section>
<section class="section-alt container text-center"><p class="lede mx-auto">&ldquo;A short quote from a happy customer.&rdquo;</p><p class="muted">Name, Title at Company</p></section>
<footer class="footer container text-center">&copy; 2026 Brand.</footer>"##,
        extra_css: &[],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file — inline <style>, no external stylesheets, fonts, or CDN links.",
    },
    Blueprint {
        id: "portfolio",
        label: "Personal Portfolio",
        hint: "Hero, about, skills, project grid, contact",
        default_filename: "portfolio.html",
        keywords: &["portfolio", "resume site", "cv website", "personal website", "personal site"],
        body: r##"<header class="navbar"><div class="logo">Jane Doe</div><nav><a href="#work">Work</a><a href="#about">About</a><a href="#contact">Contact</a></nav></header>
<section class="hero container">
  <h1>Hi, I'm Jane — I design and build digital products</h1>
  <p class="lede mx-auto">A one-line summary of what you do and who you do it for.</p>
</section>
<section id="work" class="section container">
  <h2>Selected work</h2>
  <div class="grid-3" style="margin-top:2rem">
    <div class="card"><h3>Project One</h3><p class="muted">A short line describing the project and the role you played.</p></div>
    <div class="card"><h3>Project Two</h3><p class="muted">A short line describing the project and the role you played.</p></div>
    <div class="card"><h3>Project Three</h3><p class="muted">A short line describing the project and the role you played.</p></div>
  </div>
</section>
<section id="about" class="section section-alt container">
  <h2>About</h2>
  <p class="lede">A couple of sentences of background — where you've worked, what you specialize in, and what kind of projects you're looking for.</p>
</section>
<section id="contact" class="section container text-center">
  <h2>Let's work together</h2>
  <p class="lede mx-auto">Open to freelance and full-time opportunities.</p>
  <a class="btn btn-primary" href="mailto:hello@example.com">Say hello</a>
</section>
<footer class="footer container text-center">&copy; 2026 Jane Doe</footer>"##,
        extra_css: &[],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file.",
    },
    Blueprint {
        id: "agency",
        label: "Creative Agency Site",
        hint: "Hero, services, case studies, team, contact CTA",
        default_filename: "agency.html",
        keywords: &["agency", "studio site", "creative agency", "design studio"],
        body: r##"<header class="navbar"><div class="logo">Studio</div><nav><a href="#services">Services</a><a href="#team">Team</a><a class="btn btn-primary btn-sm" href="#contact">Start a project</a></nav></header>
<section class="hero container"><h1>We help ambitious brands look and feel the part</h1><p class="lede mx-auto">A design and strategy studio for founders who care about the details.</p></section>
<section id="services" class="section section-alt container">
  <h2 class="text-center">What we do</h2>
  <div class="grid-3" style="margin-top:2rem">
    <div class="card"><h3>Brand identity</h3><p class="muted">Logo and visual language.</p></div>
    <div class="card"><h3>Web design</h3><p class="muted">Marketing sites and product design.</p></div>
    <div class="card"><h3>Motion &amp; content</h3><p class="muted">Video and campaign content.</p></div>
  </div>
</section>
<section id="team" class="section container">
  <h2 class="text-center">The team</h2>
  <div class="grid-2" style="margin-top:2rem;max-width:480px;margin-left:auto;margin-right:auto">
    <div class="card text-center"><div class="avatar mx-auto" style="margin-bottom:.75rem">AB</div><h3>Alex Byrne</h3><p class="muted">Creative Director</p></div>
    <div class="card text-center"><div class="avatar mx-auto" style="margin-bottom:.75rem">CD</div><h3>Casey Diaz</h3><p class="muted">Lead Designer</p></div>
  </div>
</section>
<section id="contact" class="section section-alt container text-center"><h2>Have a project in mind?</h2><a class="btn btn-primary" href="#">Get in touch</a></section>
<footer class="footer container text-center">&copy; 2026 Studio</footer>"##,
        extra_css: &[CSS_AVATAR],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file.",
    },
    Blueprint {
        id: "pricing-page",
        label: "Pricing Page",
        hint: "Header, three-tier pricing table, FAQ",
        default_filename: "pricing.html",
        keywords: &["pricing page", "pricing table", "plans page", "subscription plans"],
        body: r##"<header class="navbar"><div class="logo">Brand</div><nav><a href="#">Home</a></nav></header>
<section class="section container text-center"><h1>Plans for every stage</h1><p class="lede mx-auto">Start free, upgrade when ready.</p></section>
<section class="section container">
  <div class="grid-2" style="max-width:560px;margin:0 auto">
    <div class="card pricing-card"><h3>Free</h3><div class="price">$0</div><ul><li>1 project</li><li>Basic support</li></ul><a class="btn btn-outline btn-block" href="#">Get started</a></div>
    <div class="card pricing-card featured"><h3>Pro</h3><div class="price">$24<span>/mo</span></div><ul><li>Unlimited projects</li><li>Priority support</li></ul><a class="btn btn-primary btn-block" href="#">Get started</a></div>
  </div>
</section>
<section class="section section-alt container" style="max-width:640px">
  <h2 class="text-center">FAQ</h2>
  <div class="accordion" style="margin-top:1.5rem">
    <details open><summary>Can I change plans later?</summary><div class="accordion-body">Yes, any time from account settings.</div></details>
    <details><summary>Do you offer refunds?</summary><div class="accordion-body">Yes, within 14 days.</div></details>
  </div>
</section>
<footer class="footer container text-center">&copy; 2026 Brand</footer>"##,
        extra_css: &[CSS_PRICING_CARD, CSS_ACCORDION],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file.",
    },
    Blueprint {
        id: "contact-page",
        label: "Contact Page",
        hint: "Header, contact form, info card",
        default_filename: "contact.html",
        keywords: &["contact page", "contact form", "get in touch page"],
        body: r##"<header class="navbar"><div class="logo">Brand</div><nav><a href="#">Home</a></nav></header>
<section class="section container">
  <div class="hero-split">
    <div>
      <h1>Get in touch</h1>
      <p class="lede">Have a question or want to work together? Send a message and we'll reply within a day.</p>
      <div style="margin-top:1.5rem"><p class="muted">Email<br><strong>hello@example.com</strong></p><p class="muted">Phone<br><strong>+1 (555) 000-0000</strong></p></div>
    </div>
    <div class="card">
      <form>
        <div class="form-group"><label>Name</label><input type="text" placeholder="Your name"></div>
        <div class="form-group"><label>Email</label><input type="email" placeholder="you@example.com"></div>
        <div class="form-group"><label>Message</label><textarea placeholder="How can we help?"></textarea></div>
        <button type="submit" class="btn btn-primary btn-block">Send message</button>
      </form>
    </div>
  </div>
</section>
<footer class="footer container text-center">&copy; 2026 Brand</footer>"##,
        extra_css: &[CSS_HERO_SPLIT, CSS_FORM_GROUP],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file — the form doesn't need to submit anywhere real.",
    },
    Blueprint {
        id: "about-page",
        label: "About / Company Page",
        hint: "Mission statement, stats, team grid",
        default_filename: "about.html",
        keywords: &["about page", "about us page", "company page", "our team page"],
        body: r##"<header class="navbar"><div class="logo">Brand</div><nav><a href="#">Home</a></nav></header>
<section class="section container text-center"><h1>Our mission</h1><p class="lede mx-auto">What the company exists to do, and for whom.</p></section>
<section class="section section-alt container">
  <div class="grid-3">
    <div class="stat"><div class="num">120+</div><div class="label">Team members</div></div>
    <div class="stat"><div class="num">2018</div><div class="label">Founded</div></div>
    <div class="stat"><div class="num">$12M</div><div class="label">Raised</div></div>
  </div>
</section>
<section class="section container">
  <h2 class="text-center">Leadership</h2>
  <div class="grid-2" style="margin-top:2rem;max-width:480px;margin-left:auto;margin-right:auto">
    <div class="card text-center"><div class="avatar mx-auto" style="margin-bottom:.75rem">AB</div><h3>Name</h3><p class="muted">Title</p></div>
    <div class="card text-center"><div class="avatar mx-auto" style="margin-bottom:.75rem">CD</div><h3>Name</h3><p class="muted">Title</p></div>
  </div>
</section>
<footer class="footer container text-center">&copy; 2026 Brand</footer>"##,
        extra_css: &[CSS_STAT, CSS_AVATAR],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file.",
    },
    Blueprint {
        id: "coming-soon",
        label: "Coming Soon Page",
        hint: "Centered hero, email capture, launch messaging",
        default_filename: "coming-soon.html",
        keywords: &["coming soon", "waitlist", "launching soon", "notify me page", "under construction"],
        body: r##"<div class="container" style="min-height:100vh;display:flex;flex-direction:column;align-items:center;justify-content:center;text-align:center">
  <span class="eyebrow">Launching soon</span>
  <h1 style="font-size:clamp(2rem,6vw,3.5rem)">Something new is on the way</h1>
  <p class="lede mx-auto">Leave your email and we'll let you know the moment it's ready.</p>
  <form style="display:flex;gap:0.5rem;margin-top:1.5rem;flex-wrap:wrap;justify-content:center">
    <input type="email" placeholder="you@example.com" style="width:auto;min-width:240px">
    <button type="submit" class="btn btn-primary">Notify me</button>
  </form>
  <div class="muted" style="margin-top:2rem">Follow along on <a href="#">Twitter</a></div>
</div>"##,
        extra_css: &[],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file, one centered section, no navbar needed.",
    },
    Blueprint {
        id: "error-404",
        label: "404 Error Page",
        hint: "Centered error message with a way back",
        default_filename: "404.html",
        keywords: &["404 page", "error page", "page not found", "not found page"],
        body: r##"<div class="container" style="min-height:100vh;display:flex;flex-direction:column;align-items:center;justify-content:center;text-align:center">
  <div class="eyebrow">404</div>
  <h1>This page took a wrong turn</h1>
  <p class="lede mx-auto">The page you're looking for doesn't exist or may have moved.</p>
  <a class="btn btn-primary" href="/" style="margin-top:1rem">Back to homepage</a>
</div>"##,
        extra_css: &[],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file, minimal — one centered block.",
    },
    Blueprint {
        id: "newsletter",
        label: "Newsletter Signup Page",
        hint: "Hero, benefits list, signup form",
        default_filename: "newsletter.html",
        keywords: &["newsletter", "email signup page", "subscribe page"],
        body: r##"<div class="container section text-center">
  <span class="eyebrow">Weekly newsletter</span>
  <h1>Get the best ideas in your inbox</h1>
  <p class="lede mx-auto">One short, useful email every week. No spam, unsubscribe anytime.</p>
  <form style="display:flex;gap:0.5rem;margin-top:1.5rem;flex-wrap:wrap;justify-content:center">
    <input type="email" placeholder="you@example.com" style="width:auto;min-width:260px">
    <button type="submit" class="btn btn-primary">Subscribe</button>
  </form>
  <div class="grid-3" style="margin-top:3rem;text-align:left">
    <div class="card"><h3>Curated</h3><p class="muted">Only the ideas worth your five minutes.</p></div>
    <div class="card"><h3>Concise</h3><p class="muted">A quick read, every single time.</p></div>
    <div class="card"><h3>Free</h3><p class="muted">Always free, forever.</p></div>
  </div>
</div>"##,
        extra_css: &[],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file.",
    },
    Blueprint {
        id: "event-landing",
        label: "Event / Conference Page",
        hint: "Hero with date, schedule, speakers, registration",
        default_filename: "event.html",
        keywords: &["event page", "conference", "meetup page", "summit", "webinar page"],
        body: r##"<header class="navbar"><div class="logo">EventName</div><nav><a href="#speakers">Speakers</a><a class="btn btn-primary btn-sm" href="#register">Register</a></nav></header>
<section class="hero container"><span class="eyebrow">March 14–15, 2026 · San Francisco</span><h1>The event for people who build things</h1><p class="lede mx-auto">Two days of talks, workshops, and conversations.</p><div class="hero-actions"><a class="btn btn-primary" href="#register">Reserve your spot</a></div></section>
<section id="speakers" class="section section-alt container">
  <h2 class="text-center">Speakers</h2>
  <div class="grid-2" style="margin-top:2rem;max-width:480px;margin-left:auto;margin-right:auto">
    <div class="card text-center"><div class="avatar mx-auto" style="margin-bottom:.75rem">SP</div><h3>Speaker Name</h3><p class="muted">Title, Company</p></div>
    <div class="card text-center"><div class="avatar mx-auto" style="margin-bottom:.75rem">SP</div><h3>Speaker Name</h3><p class="muted">Title, Company</p></div>
  </div>
</section>
<section id="register" class="section container text-center"><h2>Save your seat</h2><a class="btn btn-primary" href="#">Register now</a></section>
<footer class="footer container text-center">&copy; 2026 EventName</footer>"##,
        extra_css: &[CSS_AVATAR],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file.",
    },
    Blueprint {
        id: "restaurant",
        label: "Restaurant / Menu Site",
        hint: "Hero, menu categories, reservation CTA",
        default_filename: "restaurant.html",
        keywords: &["restaurant", "menu site", "cafe site", "food menu", "bistro"],
        body: r##"<header class="navbar"><div class="logo">Restaurant Name</div><nav><a href="#menu">Menu</a><a class="btn btn-primary btn-sm" href="#reserve">Reserve</a></nav></header>
<section class="hero container"><h1>Seasonal, local, unforgettable</h1><p class="lede mx-auto">A short line describing the cuisine and atmosphere.</p></section>
<section id="menu" class="section section-alt container" style="max-width:480px">
  <h2 class="text-center">Menu</h2>
  <div style="margin-top:1.5rem">
    <div class="list-row"><span>Dish name</span><span class="muted">$12</span></div>
    <div class="list-row"><span>Dish name</span><span class="muted">$26</span></div>
    <div class="list-row"><span>Dish name</span><span class="muted">$14</span></div>
  </div>
  <p class="muted text-center" style="margin-top:1.5rem">Tue–Sun · 5pm–11pm · 123 Main Street</p>
</section>
<section id="reserve" class="section container text-center"><h2>Book a table</h2><a class="btn btn-primary" href="#">Reserve now</a></section>
<footer class="footer container text-center">&copy; 2026 Restaurant Name</footer>"##,
        extra_css: &[CSS_LIST_ROW],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file.",
    },
    Blueprint {
        id: "real-estate",
        label: "Real Estate Listings Page",
        hint: "Header, filters, property grid",
        default_filename: "listings.html",
        keywords: &["real estate", "property listing", "listings page", "housing site", "rentals page"],
        body: r##"<header class="navbar"><div class="logo">Realty</div><nav><a href="#">Buy</a><a href="#">Rent</a><a href="#">Sell</a></nav></header>
<section class="section container">
  <h1>Find your next home</h1>
  <div class="card" style="margin-top:1rem"><div class="grid-3"><input placeholder="Location"><select><option>Any price</option></select><button class="btn btn-primary">Search</button></div></div>
  <div class="grid-3" style="margin-top:2rem">
    <div class="card"><div class="badge">For sale</div><h3>$480,000</h3><p class="muted">3 bed · 2 bath · 1,450 sqft</p><p class="muted">123 Oak Street</p></div>
    <div class="card"><div class="badge">For sale</div><h3>$620,000</h3><p class="muted">4 bed · 3 bath · 2,100 sqft</p><p class="muted">456 Maple Avenue</p></div>
    <div class="card"><div class="badge">For rent</div><h3>$2,400/mo</h3><p class="muted">2 bed · 1 bath · 900 sqft</p><p class="muted">789 Pine Lane</p></div>
  </div>
</section>
<footer class="footer container text-center">&copy; 2026 Realty</footer>"##,
        extra_css: &[],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file.",
    },
    Blueprint {
        id: "job-board",
        label: "Job Board Listing Page",
        hint: "Header, filters sidebar, job list",
        default_filename: "jobs.html",
        keywords: &["job board", "job listings", "careers page", "job search site"],
        body: r##"<header class="navbar"><div class="logo">Jobs</div><nav><a href="#">Post a job</a></nav></header>
<div class="app-shell container" style="padding-top:2rem">
  <aside class="sidebar">
    <h3 style="font-size:.9rem">Filters</h3>
    <div class="form-group"><label>Role</label><select><option>All roles</option><option>Engineering</option></select></div>
  </aside>
  <main class="app-main">
    <div class="card list-row"><div><h3>Senior Product Designer</h3><p class="muted">Company Name · Remote</p></div><span class="badge">Full-time</span></div>
    <div class="card list-row" style="margin-top:1rem"><div><h3>Backend Engineer</h3><p class="muted">Company Name · New York</p></div><span class="badge">Full-time</span></div>
  </main>
</div>"##,
        extra_css: &[CSS_SIDEBAR_SHELL, CSS_LIST_ROW, CSS_FORM_GROUP],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file.",
    },
    Blueprint {
        id: "faq-page",
        label: "FAQ Page",
        hint: "Header, accordion of questions",
        default_filename: "faq.html",
        keywords: &["faq page", "faq", "frequently asked questions"],
        body: r##"<header class="navbar"><div class="logo">Brand</div><nav><a href="#">Home</a></nav></header>
<section class="section container" style="max-width:720px">
  <h1 class="text-center">Frequently asked questions</h1>
  <div class="accordion" style="margin-top:2rem">
    <details open><summary>What is this product?</summary><div class="accordion-body">A short, clear answer to the question.</div></details>
    <details><summary>How much does it cost?</summary><div class="accordion-body">A short, clear answer to the question.</div></details>
    <details><summary>Can I cancel anytime?</summary><div class="accordion-body">A short, clear answer to the question.</div></details>
    <details><summary>Do you offer support?</summary><div class="accordion-body">A short, clear answer to the question.</div></details>
  </div>
</section>
<footer class="footer container text-center">&copy; 2026 Brand</footer>"##,
        extra_css: &[CSS_ACCORDION],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file.",
    },
    Blueprint {
        id: "changelog",
        label: "Changelog / Release Notes Page",
        hint: "Header, timeline of dated version entries",
        default_filename: "changelog.html",
        keywords: &["changelog", "release notes", "whats new page", "version history"],
        body: r##"<header class="navbar"><div class="logo">Brand</div><nav><a href="#">Home</a><a href="#">Docs</a></nav></header>
<section class="section container" style="max-width:720px">
  <h1>Changelog</h1>
  <div class="card" style="margin-bottom:1.25rem"><div class="badge">v2.4.0</div><p class="muted" style="margin-top:0.5rem">March 2026</p><h3>Faster search, new dashboard</h3><p class="muted">A short description of what changed and why it matters.</p></div>
  <div class="card" style="margin-bottom:1.25rem"><div class="badge">v2.3.0</div><p class="muted" style="margin-top:0.5rem">February 2026</p><h3>Dark mode and keyboard shortcuts</h3><p class="muted">A short description of what changed and why it matters.</p></div>
  <div class="card"><div class="badge">v2.2.0</div><p class="muted" style="margin-top:0.5rem">January 2026</p><h3>Initial public release</h3><p class="muted">A short description of what changed and why it matters.</p></div>
</section>"##,
        extra_css: &[],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file.",
    },
    Blueprint {
        id: "status-page",
        label: "Service Status Page",
        hint: "Header, overall status banner, per-service status list",
        default_filename: "status.html",
        keywords: &["status page", "uptime page", "system status", "service status"],
        body: r##"<header class="navbar"><div class="logo">Brand Status</div></header>
<section class="section container" style="max-width:720px">
  <div class="card text-center" style="border-color:var(--accent)"><h2 style="color:var(--accent)">All systems operational</h2></div>
  <div class="card" style="margin-top:1.5rem">
    <div class="list-row"><span>API</span><span class="badge">Operational</span></div>
    <div class="list-row"><span>Web app</span><span class="badge">Operational</span></div>
    <div class="list-row"><span>Email delivery</span><span class="badge">Operational</span></div>
    <div class="list-row"><span>Webhooks</span><span class="badge">Operational</span></div>
  </div>
  <p class="muted text-center" style="margin-top:1rem">Last updated a few minutes ago</p>
</section>"##,
        extra_css: &[CSS_LIST_ROW],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file.",
    },
    Blueprint {
        id: "docs-page",
        label: "Documentation Page",
        hint: "Sidebar nav, article content, code sample",
        default_filename: "docs.html",
        keywords: &["docs page", "documentation", "api docs", "developer docs", "wiki page"],
        body: r##"<header class="navbar"><div class="logo">Docs</div><nav><a href="#">Guides</a><a href="#">API Reference</a></nav></header>
<div class="app-shell container" style="padding-top:1.5rem">
  <aside class="sidebar">
    <a class="active" href="#">Getting started</a>
    <a href="#">Installation</a>
    <a href="#">Configuration</a>
    <a href="#">API Reference</a>
  </aside>
  <main class="app-main" style="max-width:640px">
    <h1>Getting started</h1>
    <p>A short introduction to what this page covers and what the reader will be able to do after reading it.</p>
    <h2>Installation</h2>
    <p>Install the package using your package manager of choice.</p>
    <pre class="card" style="font-family:monospace;overflow:auto">npm install package-name</pre>
    <h2>Usage</h2>
    <p>A short example showing the most common use case.</p>
  </main>
</div>"##,
        extra_css: &[CSS_SIDEBAR_SHELL],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file.",
    },
    Blueprint {
        id: "blog-home",
        label: "Blog Homepage",
        hint: "Header, featured post, post grid",
        default_filename: "blog.html",
        keywords: &["blog homepage", "blog page", "blog site", "blog listing"],
        body: r##"<header class="navbar"><div class="logo">The Blog</div><nav><a href="#">Home</a><a href="#">Topics</a></nav></header>
<section class="section container">
  <div class="card" style="margin-bottom:2rem"><span class="badge">Featured</span><h1 style="margin-top:0.75rem">A compelling headline for the featured post</h1><p class="lede">A one or two sentence summary that pulls the reader in.</p><p class="muted">By Author Name · March 12, 2026</p></div>
  <div class="grid-3">
    <div class="card"><span class="badge">Category</span><h3 style="margin-top:0.5rem">Post title goes here</h3><p class="muted">Short summary of the post.</p></div>
    <div class="card"><span class="badge">Category</span><h3 style="margin-top:0.5rem">Post title goes here</h3><p class="muted">Short summary of the post.</p></div>
    <div class="card"><span class="badge">Category</span><h3 style="margin-top:0.5rem">Post title goes here</h3><p class="muted">Short summary of the post.</p></div>
  </div>
</section>
<footer class="footer container text-center">&copy; 2026 The Blog</footer>"##,
        extra_css: &[],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file.",
    },
    Blueprint {
        id: "blog-post",
        label: "Blog Article Page",
        hint: "Header, article body, author bio, comments",
        default_filename: "article.html",
        keywords: &["blog post", "blog article", "article page"],
        body: r##"<header class="navbar"><div class="logo">The Blog</div><nav><a href="#">Home</a></nav></header>
<article class="section container" style="max-width:680px">
  <span class="eyebrow">Category</span>
  <h1>A compelling, specific article headline</h1>
  <p class="muted">By Author Name · March 12, 2026 · 6 min read</p>
  <p style="margin-top:2rem">Opening paragraph that hooks the reader and states what the article covers.</p>
  <h2>A section heading</h2>
  <p>Body content explaining the point in this section, with enough detail to be genuinely useful.</p>
  <h2>Another section heading</h2>
  <p>More body content, continuing the argument or explanation.</p>
  <div class="card" style="margin-top:2rem;display:flex;gap:1rem;align-items:center"><div class="avatar">AN</div><div><strong>Author Name</strong><p class="muted" style="margin:0">A one-line author bio.</p></div></div>
</article>
<footer class="footer container text-center">&copy; 2026 The Blog</footer>"##,
        extra_css: &[CSS_AVATAR],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file.",
    },
    Blueprint {
        id: "product-page",
        label: "Product Page (E-commerce)",
        hint: "Gallery placeholder, product info, add-to-cart, reviews",
        default_filename: "product.html",
        keywords: &["product page", "product detail page", "item page", "product listing page"],
        body: r##"<header class="navbar"><div class="logo">Shop</div><nav><a href="#">All products</a><a href="#">Cart</a></nav></header>
<section class="section container">
  <div class="hero-split">
    <div class="card" style="aspect-ratio:1/1;display:flex;align-items:center;justify-content:center;color:var(--ink-faint)">Product image</div>
    <div>
      <span class="eyebrow">Category</span>
      <h1>Product name</h1>
      <p class="price" style="font-size:1.75rem;font-weight:800">$48.00</p>
      <p class="lede">A short, benefit-focused product description.</p>
      <div class="form-group"><label>Size</label><select><option>Small</option><option>Medium</option><option>Large</option></select></div>
      <button class="btn btn-primary btn-block">Add to cart</button>
    </div>
  </div>
</section>
<section class="section section-alt container">
  <h2>Customer reviews</h2>
  <div class="card" style="margin-top:1rem"><strong>&#9733;&#9733;&#9733;&#9733;&#9733;</strong><p class="muted" style="margin-top:0.5rem">&ldquo;A short, specific review quote.&rdquo; — Customer name</p></div>
</section>
<footer class="footer container text-center">&copy; 2026 Shop</footer>"##,
        extra_css: &[CSS_HERO_SPLIT, CSS_FORM_GROUP],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file.",
    },
    Blueprint {
        id: "cart-checkout",
        label: "Cart / Checkout Page",
        hint: "Cart line items, order summary, checkout form",
        default_filename: "checkout.html",
        keywords: &["cart page", "checkout page", "shopping cart page"],
        body: r##"<header class="navbar"><div class="logo">Shop</div></header>
<section class="section container">
  <h1>Checkout</h1>
  <div class="hero-split" style="align-items:start">
    <div class="card">
      <h3>Shipping details</h3>
      <div class="form-group"><label>Full name</label><input placeholder="Jane Doe"></div>
      <div class="form-group"><label>Address</label><input placeholder="123 Main Street"></div>
      <div class="grid-2"><div class="form-group"><label>City</label><input></div><div class="form-group"><label>ZIP</label><input></div></div>
      <button class="btn btn-primary btn-block">Place order</button>
    </div>
    <div class="card">
      <h3>Order summary</h3>
      <div class="list-row"><span>Product name x1</span><span>$48.00</span></div>
      <div class="list-row"><span>Shipping</span><span>$5.00</span></div>
      <div class="list-row" style="font-weight:700"><span>Total</span><span>$53.00</span></div>
    </div>
  </div>
</section>"##,
        extra_css: &[CSS_HERO_SPLIT, CSS_LIST_ROW, CSS_FORM_GROUP],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file — the form doesn't need to submit anywhere real.",
    },
    Blueprint {
        id: "login-signup",
        label: "Login / Signup Page",
        hint: "Centered auth card with form and toggle link",
        default_filename: "login.html",
        keywords: &["login page", "signup page", "sign up page", "register page", "auth page", "sign in page"],
        body: r##"<div class="container" style="min-height:100vh;display:flex;align-items:center;justify-content:center">
  <div class="card" style="max-width:380px;width:100%">
    <h2 class="text-center">Welcome back</h2>
    <p class="muted text-center" style="margin-bottom:1.5rem">Sign in to your account</p>
    <div class="form-group"><label>Email</label><input type="email" placeholder="you@example.com"></div>
    <div class="form-group"><label>Password</label><input type="password" placeholder="&bull;&bull;&bull;&bull;&bull;&bull;&bull;&bull;"></div>
    <button class="btn btn-primary btn-block">Sign in</button>
    <p class="muted text-center" style="margin-top:1.25rem">Don't have an account? <a href="#">Sign up</a></p>
  </div>
</div>"##,
        extra_css: &[CSS_FORM_GROUP],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file.",
    },
    Blueprint {
        id: "dashboard",
        label: "Admin Dashboard",
        hint: "Sidebar nav, stat cards, data table",
        default_filename: "dashboard.html",
        keywords: &["dashboard", "admin panel", "admin dashboard", "analytics dashboard"],
        body: r##"<div class="app-shell">
  <aside class="sidebar">
    <div class="logo" style="margin-bottom:1.5rem">Admin</div>
    <a class="active" href="#">Overview</a>
    <a href="#">Orders</a>
    <a href="#">Settings</a>
  </aside>
  <main class="app-main">
    <h1>Overview</h1>
    <div class="grid-3" style="margin-top:1.5rem">
      <div class="card stat"><div class="num">2,481</div><div class="label">Total users</div></div>
      <div class="card stat"><div class="num">$18,240</div><div class="label">Revenue (30d)</div></div>
      <div class="card stat"><div class="num">4.8%</div><div class="label">Conversion rate</div></div>
    </div>
    <div class="card" style="margin-top:1.5rem">
      <h3>Recent orders</h3>
      <table><thead><tr><th>Order</th><th>Customer</th><th>Status</th><th>Amount</th></tr></thead>
      <tbody><tr><td>#1042</td><td>Jane Doe</td><td><span class="badge">Paid</span></td><td>$84.00</td></tr></tbody></table>
    </div>
  </main>
</div>"##,
        extra_css: &[CSS_SIDEBAR_SHELL, CSS_STAT, CSS_TABLE],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file.",
    },
    Blueprint {
        id: "todo-app",
        label: "Todo List App",
        hint: "Input, list with checkboxes and delete, filter tabs",
        default_filename: "todo-app.html",
        keywords: &["todo", "to-do", "to do list", "task list app", "task manager"],
        body: r##"<div class="container" style="max-width:480px;padding-top:3rem">
  <h1 class="text-center">Tasks</h1>
  <div class="card">
    <form id="add-form" style="display:flex;gap:0.5rem;margin-bottom:1rem">
      <input id="new-task" placeholder="Add a task…">
      <button class="btn btn-primary" type="submit">Add</button>
    </form>
    <div class="tabs">
      <div class="tab active" data-filter="all">All</div>
      <div class="tab" data-filter="active">Active</div>
      <div class="tab" data-filter="done">Done</div>
    </div>
    <div id="list"></div>
  </div>
</div>"##,
        extra_css: &[CSS_TABS, CSS_LIST_ROW],
        script: r##"const state={tasks:[{id:1,text:'Try the demo',done:false},{id:2,text:'Edit this with AI',done:false}],filter:'all'};
function render(){
  const vis=state.tasks.filter(t=>state.filter==='all'||(state.filter==='active'&&!t.done)||(state.filter==='done'&&t.done));
  document.getElementById('list').innerHTML=vis.map(t=>`<div class="list-row"><label style="display:flex;gap:.6rem;cursor:pointer"><input type="checkbox" data-id="${t.id}" class="toggle" ${t.done?'checked':''} style="width:auto"><span style="${t.done?'text-decoration:line-through;color:var(--ink-faint)':''}">${t.text}</span></label><button class="btn btn-outline btn-sm delete" data-id="${t.id}">Delete</button></div>`).join('')||'<p class="muted">Nothing here.</p>';
  document.querySelectorAll('.toggle').forEach(el=>el.onchange=()=>{state.tasks.find(t=>t.id===Number(el.dataset.id)).done=el.checked;render();});
  document.querySelectorAll('.delete').forEach(el=>el.onclick=()=>{state.tasks=state.tasks.filter(t=>t.id!==Number(el.dataset.id));render();});
}
document.getElementById('add-form').onsubmit=(e)=>{
  e.preventDefault();
  const input=document.getElementById('new-task');
  if(!input.value.trim())return;
  state.tasks.push({id:Date.now(),text:input.value.trim(),done:false});
  input.value='';render();
};
document.querySelectorAll('.tab').forEach(tab=>tab.onclick=()=>{
  document.querySelectorAll('.tab').forEach(t=>t.classList.remove('active'));
  tab.classList.add('active');state.filter=tab.dataset.filter;render();
});
render();"##,
        extra_rules: "Keep it a single self-contained HTML file — inline <style> and vanilla <script>, no build step or external libraries. Follow the state object + render() function + event listener pattern from the reference.",
    },
    Blueprint {
        id: "calculator-app",
        label: "Calculator App",
        hint: "Display + button keypad, basic arithmetic",
        default_filename: "calculator.html",
        keywords: &["calculator"],
        body: r##"<div class="container" style="max-width:320px;padding-top:3rem">
  <div class="card">
    <div id="display" style="text-align:right;font-size:2rem;font-family:var(--font-heading);padding:1rem 0.5rem;min-height:2.5rem;overflow:hidden">0</div>
    <div id="keys" style="display:grid;grid-template-columns:repeat(4,1fr);gap:0.5rem;margin-top:0.75rem"></div>
  </div>
</div>"##,
        extra_css: &["#keys button{padding:1rem 0;font-size:1.1rem}#keys button.op{background:var(--accent-soft);color:var(--accent)}#keys button.eq{background:var(--accent);color:var(--accent-ink);grid-column:span 2}"],
        script: r##"const display = document.getElementById('display');
let expr = '';

function render() { display.textContent = expr || '0'; }

const keys = ['7','8','9','/','4','5','6','*','1','2','3','-','0','.','C','+','='];
const keysEl = document.getElementById('keys');
keysEl.innerHTML = keys.map(k => {
  const cls = ['+','-','*','/'].includes(k) ? 'btn btn-outline op' : (k === '=' ? 'btn eq' : 'btn btn-outline');
  return `<button class="${cls}" data-key="${k}">${k}</button>`;
}).join('');

keysEl.querySelectorAll('button').forEach(btn => btn.addEventListener('click', () => {
  const key = btn.dataset.key;
  if (key === 'C') { expr = ''; }
  else if (key === '=') {
    try { expr = String(Function('"use strict";return (' + expr + ')')()); }
    catch { expr = 'Error'; }
  } else { expr += key; }
  render();
}));

render();"##,
        extra_rules: "Keep it a single self-contained HTML file — inline <style> and vanilla <script>, no build step or external libraries.",
    },
    Blueprint {
        id: "quiz-app",
        label: "Quiz App",
        hint: "One question at a time, multiple choice, score at the end",
        default_filename: "quiz.html",
        keywords: &["quiz"],
        body: r##"<div class="container" style="max-width:480px;padding-top:3rem">
  <div class="card">
    <div id="progress" class="muted">Question 1 of 2</div>
    <h2 id="question"></h2>
    <div id="options" style="display:flex;flex-direction:column;gap:.6rem;margin-top:1rem"></div>
  </div>
</div>"##,
        extra_css: &[],
        script: r##"const questions=[{q:'What is the capital of France?',options:['Berlin','Paris','Madrid'],answer:1},{q:'What is 7 x 6?',options:['42','36','48'],answer:0}];
let current=0,score=0;
function render(){
  if(current>=questions.length){
    document.getElementById('progress').textContent='Finished';
    document.getElementById('question').textContent=`You scored ${score} out of ${questions.length}`;
    document.getElementById('options').innerHTML='';
    return;
  }
  const item=questions[current];
  document.getElementById('progress').textContent=`Question ${current+1} of ${questions.length}`;
  document.getElementById('question').textContent=item.q;
  document.getElementById('options').innerHTML=item.options.map((opt,i)=>`<button class="btn btn-outline btn-block" data-i="${i}">${opt}</button>`).join('');
  document.querySelectorAll('#options button').forEach(btn=>btn.onclick=()=>{
    if(Number(btn.dataset.i)===item.answer)score++;
    current++;render();
  });
}
render();"##,
        extra_rules: "Keep it a single self-contained HTML file — inline <style> and vanilla <script>, no build step or external libraries.",
    },
    Blueprint {
        id: "timer-app",
        label: "Timer / Stopwatch App",
        hint: "Large time display, start/pause/reset controls",
        default_filename: "timer.html",
        keywords: &["timer", "stopwatch", "countdown"],
        body: r##"<div class="container text-center" style="max-width:360px;padding-top:4rem">
  <div id="display" style="font-size:3.5rem;font-family:var(--font-heading);font-weight:700">00:00</div>
  <div style="display:flex;gap:0.75rem;justify-content:center;margin-top:1.5rem">
    <button id="toggle" class="btn btn-primary">Start</button>
    <button id="reset" class="btn btn-outline">Reset</button>
  </div>
</div>"##,
        extra_css: &[],
        script: r##"let seconds = 0;
let running = false;
let handle = null;
const display = document.getElementById('display');
const toggleBtn = document.getElementById('toggle');

function format(total) {
  const m = String(Math.floor(total / 60)).padStart(2, '0');
  const s = String(total % 60).padStart(2, '0');
  return `${m}:${s}`;
}

function tick() { seconds++; display.textContent = format(seconds); }

toggleBtn.addEventListener('click', () => {
  running = !running;
  toggleBtn.textContent = running ? 'Pause' : 'Start';
  if (running) handle = setInterval(tick, 1000);
  else clearInterval(handle);
});

document.getElementById('reset').addEventListener('click', () => {
  clearInterval(handle);
  running = false;
  seconds = 0;
  toggleBtn.textContent = 'Start';
  display.textContent = format(0);
});"##,
        extra_rules: "Keep it a single self-contained HTML file — inline <style> and vanilla <script>, no build step or external libraries.",
    },
    Blueprint {
        id: "weather-app",
        label: "Weather App",
        hint: "Search box, current conditions card, forecast list",
        default_filename: "weather.html",
        keywords: &["weather app", "weather widget"],
        body: r##"<div class="container" style="max-width:380px;padding-top:3rem">
  <form id="search" style="display:flex;gap:0.5rem;margin-bottom:1.5rem"><input id="city" placeholder="Search city…"><button class="btn btn-primary" type="submit">Go</button></form>
  <div class="card text-center">
    <div class="muted" id="city-name">San Francisco</div>
    <div style="font-size:3rem;font-weight:700;font-family:var(--font-heading)">68&deg;</div>
    <div class="muted">Partly cloudy</div>
  </div>
  <div class="grid-3" style="margin-top:1.5rem">
    <div class="card text-center"><div class="muted">Mon</div><div style="font-weight:700">70&deg;</div></div>
    <div class="card text-center"><div class="muted">Tue</div><div style="font-weight:700">66&deg;</div></div>
    <div class="card text-center"><div class="muted">Wed</div><div style="font-weight:700">72&deg;</div></div>
  </div>
</div>"##,
        extra_css: &[],
        script: r##"document.getElementById('search').onsubmit=(e)=>{
  e.preventDefault();
  const city=document.getElementById('city').value.trim();
  if(city)document.getElementById('city-name').textContent=city;
};"##,
        extra_rules: "Keep it a single self-contained HTML file — use placeholder/sample data since there's no live weather API. Inline <style> and vanilla <script> only.",
    },
    Blueprint {
        id: "notes-app",
        label: "Notes App",
        hint: "Note list sidebar, editor pane",
        default_filename: "notes.html",
        keywords: &["notes app", "note taking app"],
        body: r##"<div class="app-shell">
  <aside class="sidebar" style="width:200px">
    <button id="new-note" class="btn btn-primary btn-block btn-sm" style="margin-bottom:1rem">+ New note</button>
    <div id="note-list"></div>
  </aside>
  <main class="app-main">
    <textarea id="editor" style="min-height:70vh;font-size:1rem" placeholder="Start typing…"></textarea>
  </main>
</div>"##,
        extra_css: &[CSS_SIDEBAR_SHELL],
        script: r##"let notes=[{id:1,text:'Welcome to your notes app.'}];
let activeId=1;
function renderList(){
  document.getElementById('note-list').innerHTML=notes.map(n=>`<a href="#" data-id="${n.id}" class="${n.id===activeId?'active':''}">${(n.text.split('\n')[0]||'Untitled').slice(0,20)}</a>`).join('');
  document.querySelectorAll('#note-list a').forEach(a=>a.onclick=(e)=>{e.preventDefault();activeId=Number(a.dataset.id);renderList();renderEditor();});
}
function renderEditor(){document.getElementById('editor').value=notes.find(n=>n.id===activeId)?.text||'';}
document.getElementById('editor').oninput=(e)=>{notes.find(n=>n.id===activeId).text=e.target.value;renderList();};
document.getElementById('new-note').onclick=()=>{
  const note={id:Date.now(),text:''};
  notes.push(note);activeId=note.id;renderList();renderEditor();
};
renderList();renderEditor();"##,
        extra_rules: "Keep it a single self-contained HTML file — inline <style> and vanilla <script>, no build step or external libraries.",
    },
    Blueprint {
        id: "chat-app",
        label: "Chat UI",
        hint: "Message list bubbles, input bar",
        default_filename: "chat.html",
        keywords: &["chat app", "chat ui", "messaging app", "messenger app"],
        body: r##"<div class="container" style="max-width:420px;padding-top:2rem">
  <div class="card" style="height:70vh;display:flex;flex-direction:column">
    <div id="messages" style="flex:1;overflow-y:auto;display:flex;flex-direction:column;gap:0.6rem"></div>
    <form id="send-form" style="display:flex;gap:0.5rem;margin-top:0.75rem">
      <input id="msg-input" placeholder="Message…">
      <button class="btn btn-primary" type="submit">Send</button>
    </form>
  </div>
</div>"##,
        extra_css: &[".bubble{max-width:75%;padding:.6rem .9rem;border-radius:var(--radius-lg);font-size:.9rem}.bubble.me{align-self:flex-end;background:var(--accent);color:var(--accent-ink)}.bubble.them{align-self:flex-start;background:var(--surface-2);color:var(--ink)}"],
        script: r##"const messages = [
  { from: 'them', text: 'Hey! How\'s it going?' },
  { from: 'me', text: 'Good, just trying this out.' },
];

function render() {
  document.getElementById('messages').innerHTML = messages.map(m =>
    `<div class="bubble ${m.from === 'me' ? 'me' : 'them'}">${m.text}</div>`
  ).join('');
}

document.getElementById('send-form').addEventListener('submit', (e) => {
  e.preventDefault();
  const input = document.getElementById('msg-input');
  if (!input.value.trim()) return;
  messages.push({ from: 'me', text: input.value.trim() });
  input.value = '';
  render();
});

render();"##,
        extra_rules: "Keep it a single self-contained HTML file — inline <style> and vanilla <script>, no build step or external libraries or real backend.",
    },
    // Generic catch-alls, checked last and in this specific relative order:
    // "a webpage with a sidebar" must match sidebar (the more specific
    // signal), and a generic app request shouldn't be swallowed by the very
    // broad "webpage" keyword, so sidebar > app > webpage.
    Blueprint {
        id: "generic-sidebar",
        label: "Sidebar Layout",
        hint: "A sidebar-navigation + main-content page layout",
        default_filename: "sidebar-layout.html",
        keywords: &["sidebar", "side bar", "side nav"],
        body: r##"<div class="app-shell">
  <aside class="sidebar">
    <div class="logo" style="margin-bottom:1.5rem">Brand</div>
    <a class="active" href="#">Overview</a>
    <a href="#">Item two</a>
    <a href="#">Item three</a>
  </aside>
  <main class="app-main"><h1>Main content</h1><p>Content goes here.</p></main>
</div>"##,
        extra_css: &[CSS_SIDEBAR_SHELL],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file. Keep the sidebar + main-content flex layout from the reference.",
    },
    Blueprint {
        id: "generic-app",
        label: "Interactive App",
        hint: "A small app shell with state + render + event handlers",
        default_filename: "app.html",
        keywords: &["app", "interactive", "counter", "tracker", "game"],
        body: r##"<div class="container" style="max-width:360px;padding-top:4rem;text-align:center">
  <div class="card"><h2 id="count-display">Count: 0</h2><button id="inc" class="btn btn-primary" style="margin-top:1rem">Increment</button></div>
</div>"##,
        extra_css: &[],
        script: r##"const state = { count: 0 };
function render() { document.getElementById('count-display').textContent = `Count: ${state.count}`; }
document.getElementById('inc').addEventListener('click', () => { state.count += 1; render(); });
render();"##,
        extra_rules: "Keep it a single self-contained HTML file — inline <style> and vanilla <script>, no build step, no external libraries. Follow the state object + render() function + event listener pattern from the reference.",
    },
    Blueprint {
        id: "generic-webpage",
        label: "Webpage",
        hint: "A single-file HTML page: header, sections, footer",
        default_filename: "page.html",
        keywords: &["webpage", "web page", "a website", "html page", "homepage", "home page"],
        body: r##"<header class="navbar"><div class="logo">Brand</div><nav><a href="#">Home</a></nav></header>
<main class="section container">
  <h1>Headline goes here</h1>
  <p class="lede">Supporting subheadline text.</p>
  <section class="section-sm"><h2>Section title</h2><p>Section content.</p></section>
</main>
<footer class="footer container text-center">&copy; 2026</footer>"##,
        extra_css: &[],
        script: "",
        extra_rules: "Keep it a single self-contained HTML file.",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_specific_blueprints_before_falling_back_to_generic_ones() {
        let cases: &[(&str, &str)] = &[
            (
                "build me a saas landing page for my startup",
                "saas-landing",
            ),
            ("a personal portfolio site with my projects", "portfolio"),
            ("a pricing page with three tiers", "pricing-page"),
            ("a contact page with a form", "contact-page"),
            ("a 404 error page", "error-404"),
            ("a restaurant menu site", "restaurant"),
            ("a job board listing page", "job-board"),
            ("an faq page", "faq-page"),
            ("a blog homepage", "blog-home"),
            ("a product page for an online store", "product-page"),
            ("a login page", "login-signup"),
            ("an admin dashboard with charts", "dashboard"),
            ("a todo list app", "todo-app"),
            ("a calculator", "calculator-app"),
            ("a quiz app", "quiz-app"),
            ("a countdown timer", "timer-app"),
            ("a weather app", "weather-app"),
            ("a notes app", "notes-app"),
            ("a chat ui", "chat-app"),
        ];
        for (prompt, expected_id) in cases {
            let lower = crate::text_safe::lower(&prompt);
            let found = detect_blueprint(&lower);
            assert_eq!(
                found.map(|b| b.id),
                Some(*expected_id),
                "prompt {prompt:?} should match blueprint {expected_id:?}, got {:?}",
                found.map(|b| b.id)
            );
        }
    }

    #[test]
    fn sidebar_wins_over_generic_webpage_when_both_are_mentioned() {
        let lower = crate::text_safe::lower(&"a webpage with a sidebar");
        assert_eq!(
            detect_blueprint(&lower).map(|b| b.id),
            Some("generic-sidebar")
        );
    }

    #[test]
    fn unrelated_prompt_falls_through_to_freeform_with_no_blueprint() {
        let lower = crate::text_safe::lower(&"write a python script that renames files in a folder");
        assert!(detect_blueprint(&lower).is_none());
    }

    #[test]
    fn or_default_still_declines_clearly_non_webpage_requests() {
        let lower = crate::text_safe::lower(&"write a python script that renames files in a folder");
        assert!(detect_blueprint_or_default(&lower).is_none());
    }

    #[test]
    fn or_default_picks_generic_webpage_for_untriggered_but_page_like_prompts() {
        // "barbershop" matches none of the ~250 curated keywords, but this is
        // still clearly a request for a page — should get a real blueprint,
        // not freeform generation.
        let lower = crate::text_safe::lower(&"a page for my barbershop called elite cuts");
        assert_eq!(
            detect_blueprint_or_default(&lower).map(|b| b.id),
            Some("generic-webpage")
        );
    }

    #[test]
    fn or_default_still_prefers_a_specific_match_over_the_default() {
        let lower = crate::text_safe::lower(&"a todo list app");
        assert_eq!(
            detect_blueprint_or_default(&lower).map(|b| b.id),
            Some("todo-app")
        );
    }

    #[test]
    fn theme_keywords_pick_the_matching_theme() {
        assert_eq!(find_theme("a dark mode dashboard").id, "midnight-dark");
        assert_eq!(
            find_theme("a playful and colorful kids app").id,
            "playful-pastel"
        );
        assert_eq!(
            find_theme("a luxury and elegant jewelry brand site").id,
            "luxury-gold"
        );
    }

    #[test]
    fn theme_fallback_is_deterministic_for_the_same_prompt() {
        let a = find_theme("a landing page for my app");
        let b = find_theme("a landing page for my app");
        assert_eq!(a.id, b.id);
    }

    #[test]
    fn every_blueprint_has_a_unique_id_and_renders_without_panicking() {
        let mut seen = std::collections::HashSet::new();
        for blueprint in BLUEPRINTS {
            assert!(
                seen.insert(blueprint.id),
                "duplicate blueprint id: {}",
                blueprint.id
            );
            for theme in THEMES {
                let rendered = render_scaffold(blueprint, theme);
                assert!(rendered.contains("<!doctype html>"));
                assert!(rendered.contains(theme.vars));
            }
        }
    }

    /// Small local models are often loaded with a genuinely tiny context
    /// window (2048 tokens isn't rare on modest hardware), and that window
    /// has to hold the scaffold, the wrapper instructions, the task, AND the
    /// model's own output. An earlier version of this library's shared CSS
    /// alone measured ~1800 tokens — enough to blow the budget before
    /// generation could even start (confirmed live: a real request failed
    /// with "prompt too long, 3442 tokens, window 2048"). This is a rough
    /// chars-per-token proxy (~3.5, generous for English/HTML/CSS), not an
    /// exact tokenizer count, but it catches the failure mode: any single
    /// blueprint's rendered scaffold ballooning back up unnoticed.
    #[test]
    fn rendered_scaffold_stays_within_a_small_context_budget() {
        const MAX_SCAFFOLD_CHARS: usize = 5_600; // ~1,400 tokens
        for blueprint in BLUEPRINTS {
            for theme in THEMES {
                let rendered = render_scaffold(blueprint, theme);
                assert!(
                    rendered.len() <= MAX_SCAFFOLD_CHARS,
                    "{}/{} scaffold is {} chars (~{} tokens) — over the {}-char budget meant to leave room for instructions, the task, and the model's own output on small-context hardware",
                    blueprint.id,
                    theme.id,
                    rendered.len(),
                    rendered.len() / 4,
                    MAX_SCAFFOLD_CHARS
                );
            }
        }
    }

    #[test]
    fn every_theme_has_a_unique_id() {
        let mut seen = std::collections::HashSet::new();
        for theme in THEMES {
            assert!(seen.insert(theme.id), "duplicate theme id: {}", theme.id);
        }
    }
}

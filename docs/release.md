# Local release

The Flatpak bundles the Rust launcher, managed GTK/WebKit sign-in component, fonts, artwork, and embedded Windows bridge. GNOME Platform 50 supplies consistent GTK/WebKit libraries; the launcher is compiled inside Freedesktop SDK 25.08 rather than against this workstation's newer glibc. Wine, Proton/umu, game files, and existing prefixes remain on the host. The host helper forwards runtime configuration without replacing the host's desktop or graphics environment.

Build with `sh scripts/package-flatpak.sh`. Requires installed `org.freedesktop.Sdk//25.08`, `org.gnome.Platform//50`, Rust, cached Cargo dependencies, and host GTK3/WebKitGTK 4.1 development packages. Install the resulting file with `flatpak --user install --bundle dist/battlenet-linux-0.1.0-x86_64.flatpak`. Launch from the application menu or `flatpak run io.github.battlenet_linux.Launcher`.

The package has home/external game-directory access and permission to run host Wine/Proton through `flatpak-spawn`. It is intended for desktop portability, not isolation from the user's files. No Windows runtimes or game payloads are bundled.

## Integration status

StarCraft II online sign-in and launch were previously verified on this machine. This release adds native installation/update and launch adapters for StarCraft: Remastered, Heroes of the Storm, Overwatch, Warcraft I/II Remastered, Warcraft III: Reforged, WoW Retail/Classic/Classic Era/Anniversary, Hearthstone, Diablo II: Resurrected, Diablo III, and Diablo IV. Paths, Windows tags, and storage modes follow Blizzard's public product configurations.

At the user's request, newly added adapters have not undergone game downloads or launch testing. Compilation does not establish successful online authentication, compatibility with anti-cheat, or a playable installation. Encrypted metadata without a supported key, unfamiliar CASC formats, and changed layouts stop with an error. Server entitlements still apply. Experimental chat is implemented; account authorization and friend-list loading have been observed locally; message delivery remains unverified. See `docs/chat.md`.

WoW editions default to separate installation folders to avoid one edition replacing another. Existing shared installations can be selected in Game settings; product-specific metadata rows and executable subfolders distinguish editions. The same prefix/runtime can be reused across games.

Updates check the selected installed game at startup and periodically while idle. Cancel stops before activation; downloaded verified content can be reused. Cached downloads and append-only archives require additional disk space. Downloads are not automatically pruned in this release.

The tray supports Show, game selection, and Quit. Close-to-tray only hides the window after a StatusNotifier watcher is available; otherwise closing exits normally. Some desktops, including stock GNOME without a tray extension, do not provide a watcher.

The library uses official compact Blizzard game icons, including its favorites bar. Shop opens an in-app catalog. Product and website links open through the host default browser with error reporting. Launcher preferences and game settings use separate modal layouts; game settings group installation, runtime, updates, and authorization rather than presenting runtime diagnostics as the main flow.

Game settings now provide native folder/executable pickers, bounded discovery of installed games, Wine prefixes, and common Wine/Proton runners (Lutris, Steam/GE-Proton, umu, and Bottles). Selecting a game executable locates its installation and keeps the title's supported launch path; it does not bypass the required SC2/Heroes switcher. Wine and Proton selections preserve their inactive paths.

Scan & Repair streams checksums for indexed game data and loose install files, downloads replacements, and uses the existing staged/append-only update transaction. It targets the latest published build. Severely damaged CASC indexes/bootstrap metadata cannot currently be reconstructed automatically. The repair action has not been run against the user's game files during this change.

Chat and contacts remain visible in the right sidebar. Conversations can also be expanded. Game management actions remain available below the social panel.

## UI and session follow-up

Game pages use a bounded hero rather than filling the content area with a single poster. The footer distinguishes missing installations from launch readiness. Chat occupies its own collapsible sidebar; game management stays on game pages, context menus, and the play controls. Sidebar visibility and automatic chat connection are saved preferences.

The native shop has timed, pausable slides, previous/next and direct slide selection, responsive game cards, and category filters. Product actions open Blizzard’s store in the default browser. It is a curated game catalogue, not a synchronized store: live offers, prices, account balance and checkout are not implemented. No prices, sales, or news are fabricated.

EU/US/KR account restoration uses the native chat logon and server-issued renewal credentials. The separate website-session check is restricted to CN. Game authorizations renew through the managed browser after a 24-hour local reuse limit. See authentication.md for verification and limits.

## Game access requirements

Missing installations no longer all use the same Install action. Licensed games and subscription editions lead to access options in the official shop; an explicit “Install with existing access” action preserves installation for existing owners. Free base games retain Install. StarCraft distinguishes free Classic from licensed Remastered features, and retail WoW is distinguished from subscription-only Classic editions.

These are product access rules, not verified account entitlements. License ownership, Game Pass eligibility, and active subscription status are not currently queried. The UI explicitly labels ownership as unverified and never infers a license from installed files. Installed games continue to enforce access through Blizzard.

Reference rules: https://worldofwarcraft.blizzard.com/en-us/start ; https://eu.shop.battle.net/en-gb/product/starcraft-remastered ; https://overwatch.blizzard.com/ .


## Desktop polish and screenshots

The dark theme is explicit across buttons, menus, fields and popups, including on desktops using a light system theme. Small chat and carousel controls have larger hit areas. Main content uses available desktop width; larger viewports scale the home banner and feature images while keeping the friends sidebar anchored. Documentation screenshots use isolated preview profiles and synthetic contacts. These are launcher layout improvements; an SC2 gameplay ultrawide patch remains unimplemented.


## Catalogue artwork and account refresh

All 15 catalogue entries now have bundled official game artwork. Landscape library frames and aspect-preserving image placement avoid stretching or trimming the source art; portrait Warcraft artwork is letterboxed. WoW editions currently share WoW artwork. Missing licensed games show BUY and subscription editions show SUBSCRIBE. These describe product requirements, not verified account ownership; purchases do not automatically switch the action to Install. Existing owners retain Install with existing access.

Account menu → Refresh session reconnects using saved credentials and retains the local conversation. It is disabled during an active sign-in attempt; CN uses its existing website login flow. The separate game-authorization refresh remains in Game settings. Neither action is an entitlement query.


## Retained conversation history

Selecting a contact now requests Blizzard's retained whisper history. Both views support loading/error states and manual pagination. Live read-only calls succeeded with empty results for all four current contacts, whose missing messages were months old. This does not recover those messages. Nonempty parsing, account isolation and overlapping-page merging are covered by synthetic tests; real nonempty pages still need confirmation. See chat.md.

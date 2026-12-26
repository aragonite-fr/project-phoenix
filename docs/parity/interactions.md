# Survol, appui, transitions et curseurs (inventaire 1:1)

Relevé du 29/11/2026 dans le CSS du client 2026 en cache (`~/discord-phoenix-ref/current-client/css`, règles lues avec un extracteur sur `:hover`, `:active`, `transition`, `cursor`, `animation`) et le JS du cache (`current-client/js/88cd12de63085476.js`, module 489718, interrupteur Mana). Complète `states.md` (couleurs de chaque état) et `hover-animations.md` (icônes Lottie, zoom des icônes de barres d'outils). Anneau de parole et PiP : hors de ce relevé.

Rappel CSS : `ease` = `cubic-bezier(.25,.1,.25,1)`, `ease-out` = `cubic-bezier(0,0,.58,1)`. Une `transition` posée seulement sur `:hover` ne joue qu'à l'entrée : la sortie est instantanée.

## Courbes et durées

| Élément | Client (règle) | Phoenix | État |
|---|---|---|---|
| Pastille du rail `item__o8_Xq` | `.full-motion` height/opacity/transform .2s ease-out | `server_bar::pill`, 200 ms | ✅ |
| Tuiles Accueil / Ajouter / Découvrir `childWrapper_JJ-hgR` | scale, background-color, color .15s **ease-out** | `states::fade_to(…, 150, EASE_OUT, …)` (était l'ease-out quadratique) | ✅ corrigé |
| Icône de serveur | masque squircle fixe `svg_hqZPsU`, aucun morphing rond → carré dans la refonte 2026 | `ICON_RADIUS` fixe | ✅ |
| Boutons du panneau utilisateur `button_Y-8oZW` | background-color .2s **ease** | `fade_layer(…, 200, EASE, …)` | ✅ corrigé (courbe) |
| Boutons du compositeur `button_hfM7yP:not(.noHover)` | `transition-duration:.2s` seul, donc `all` .2s **ease** | `fade_layer(…, 200, EASE, …)` | ✅ corrigé (courbe) |
| Réactions `reaction_MmKct8` | background-color, border-color .1s ease | `fade_layer_pressed(…, 100, EASE, …)` | ✅ corrigé (courbe) |
| Barre latérale des paramètres `item_xyJHva.active` | background-color .3s ease, `:hover:not(.active)` transition none | `fade_to(…, 300, EASE, …)` | ✅ corrigé (courbe) |
| Ami du sélecteur de groupe `friend_45OTue` | `.full-motion` background-color .2s ease | `fade_layer(…, 200, EASE, …)` | ✅ corrigé (courbe) |
| Boutons Mana `button_F7qvhY` (primaire, secondaire, danger, connecté, expressif) | `:hover{transition:background-color,color,border-color,opacity .15s ease-out}` : fondu à l'entrée seulement, sortie et appui instantanés | `controls::button` : calque de fond 150 ms `EASE_OUT` pendant l'entrée, puis styles `:hover` / `:active` normaux | ✅ ajouté |
| Salons, membres, icônes d'en-tête, boutons de la barre d'actions | aucune transition de fond | instantané | ✅ |
| Barre d'actions des messages, icône | transform .4s cubic-bezier(.16,1,.3,1), scale 1.1 | `message_ext::tool_button` | ✅ (voir hover-animations.md) |
| Dossier ouvert, icône `folderIcon_RTMSuZ` | hover `--background-mod-subtle`, background-color `--custom-folder-item-animation-duration` (150ms) ease-out ; `folderButtonContent` transform 150ms ease-out | `server_bar::folder`, `fade_to(…, 150, EASE_OUT, …)` (était instantané, sur `GUILD_ICON_BG`) | ✅ corrigé |
| Boutons Mana : couleur du texte et de la bordure | fondues avec le fond (.15s ease-out) | `states::eased_fade` sur le libellé et sur un calque de bordure pendant l'entrée | ✅ corrigé |
| Tuiles Accueil / Favoris / Ajouter / Découvrir : couleur du glyphe | color .15s ease-out | `states::eased_fade` sur le glyphe, même clé que le fond | ✅ corrigé |

## Interrupteur Mana (`data-mana-component="switch"`, module 489718)

Source JS : un seul ressort `state` avec `config:{duration: reducedMotion ? 200 : 300}` (donc linéaire), cible `checked ? 1 : 0`, et `0.9` / `0.1` tant que la souris est appuyée.

| Propriété | Interpolation (plage → sortie) | Phoenix (`controls::switch`) |
|---|---|---|
| Fond | `[0,.1,.9,1]` → défaut (survol), défaut, `SWITCH_BACKGROUND_ACTIVE`, sélectionné (survol) | `switch_body`, mélange RGB par paliers |
| Bordure | `[0,.1,.9,1]` → défaut, défaut, sélectionnée, sélectionnée (variantes survol aux extrémités) | idem |
| Position du rond (`left` du svg) | plein mouvement `[0,.1,.4,.6,.9,1]` → `1,1,1,24,24,24` ; réduit `[0,.1,.9,1]` → `1,1,24,24` | `switch_thumb_left` |
| Rond (rect x, y, w, h, rx) | décoché : plage `[0,.1,.2,.5,.7,1]`, x `4,4,2.5,1,2.5,4`, y `4,7,2.5,7,2.5,4`, w `16,16,19,22,19,16`, h `16,10,19,10,19,16`, rx `8,5,9.5,5,9.5,8` ; coché : plage `[0,.3,.5,.8,.9,1]`, sorties inversées ; réduit : 16×16 fixe | `switch_thumb_rect` |
| Appui | rond aplati (état .1 ou .9 : 16×10, rx 5) et fond actif si coché | `group_active` sur le rond et le fond, sans les 30 ms de transition |
| Icônes (réglage « icônes des interrupteurs ») | morphing des chemins `d` sur `[0,.1,.9,1]` : croix → tiret → tiret → coche, couleur `SWITCH_THUMB_ICON_DEFAULT` → `_ACTIVE` | `controls::switch_icon` : les deux quadrilatères sont interpolés point par point et peints en `canvas` | ✅ corrigé |

GIF après (démo, rendu hors écran à ~18 i/s) au changelog du dashboard le 29/11. Avant : le rond sautait d'un côté à l'autre, sans animation. Après : 300 ms linéaires, le rond s'étire puis se recompresse et le fond passe par `BLURPLE_65`.

## Curseurs

| Élément | Client | Phoenix | État |
|---|---|---|---|
| Salon (`link_TNyK-N`) | `pointer`, y compris sélectionné (le `cursor:default` de `.modeSelected` est sur le conteneur, le lien garde `pointer`) | `pointer` | ✅ |
| Salon verrouillé `modeLocked_TNyK-N` | `not-allowed` | pas de salon « verrouillé » distinct dans Phoenix | ➖ |
| Membre `clickable_J1Adu_` | `pointer` au survol | `pointer` | ✅ |
| Barre d'actions, bouton désactivé `disabled_Z0MHyc` | `default`, opacité .5 | opacité .5, curseur `default` (Publier déjà publié, `toolbar::published_button`) | ✅ 26/12, test `the_disabled_bar_button_is_faded_with_the_default_cursor` |
| Bouton du compositeur désactivé `disabled_hfM7yP` | `not-allowed`, opacité .5 | — | ❌ non vérifié |
| Réaction en lecture seule `reactionReadOnly_MmKct8` | `not-allowed` | `message_ext::reaction_gate` (rules of module 707985: lurking, timeout, system DM, locked thread, media post, no `ADD_REACTIONS`), pill click and tooltip off, add buttons hidden | ✅ |
| Élément de menu non interactif / désactivé `nonInteractive_M3qk4j`, `disabled_M3qk4j` | `default` (désactivé : opacité .5, sans pointer-events) | `MenuItem::Disabled` sans `cursor_pointer` | ✅ |
| Onglet de la boîte de réception sélectionné `selected_6zZYhF` | `default` (désactivé en haut : `not-allowed`) | `default` quand l'onglet est actif (`inbox::tab_bar`) | ✅ corrigé |
| Case à cocher désactivée `checkboxOption_vTUVyc[data-disabled]` | `not-allowed`, opacité .5 | `not-allowed`, opacité .5 : transfert au maximum de destinations (`forward::checkbox`), salon suivi d'office (`community_page`) | ✅ 26/12, test `a_disabled_checkbox_is_faded_and_not_allowed` |
| Ancien curseur à poignée `grabber_p3RiOL` | `ew-resize` | le curseur Mana de Phoenix (`marker_slider`) est un rond, `pointer` | ➖ autre composant |
| Carte produit de la boutique `productCardContainer_UGbKo5` | `pointer` ; `.hovered` : aperçu translateY(-6px) .25s ease, bordure `--border-subtle` .2s, pied (prix ↔ boutons) .25s | aperçu : `states::eased_fade` 250 ms `EASE` ; bordure `--border-subtle` en fondu 200 ms ; pied : hauteur 24 → 46, prix en fondu, boutons opacité et translateY(20 % → 0) en 250 ms (`shop-ui page.rs card_sized`) | ✅ |
| Carte de la boutique `shopCard_lmQhFf` | `pointer`, `.shopCardAnimation:hover` top -4px (1s), box-shadow .5s | ancienne carte, non utilisée par la page Boutique 2026 de Phoenix | ➖ |
| Tuile d'appel `tile_7NOr2f` | `pointer`, `inherit` quand inactive | `pointer` (`call_tile`) | ✅ |

## Vérification

- `cargo check -p phoenix-app --tests` local, puis intégration par `phoenix-submit`.
- Rendus image par image de l'interrupteur et du bouton Mana après intégration (exemple `frames`, démo).

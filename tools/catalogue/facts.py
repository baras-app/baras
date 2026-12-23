"""Split generated entries into neutral facts and BARAS presentation exceptions.

The defaults here mirror `category_defaults` and `class_color` in core/src/effects/catalogue/facts.rs:
an entry gets an exception only where it differs from them.
"""

EVENTS = {
    "ability_cast": "cast",
    "effect_applied": "applied",
    "effect_removed": "removed",
    "healing_taken": "heal",
    "healing_dealt": "heal_dealt",
    "damage_taken": "damage_received",
    "charges_changed": "stack_change",
    "self_charges_changed": "own_stack_change",
}
PARTICIPANTS = {
    "local_player": "self",
    "other_players": "others",
    "group_members": "player",
    "any_except_local": "other_entity",
    "boss": "boss",
    "any": "any",
}
TARGETS = {
    "buff": "effects_a", "proc": "effects_a", "defensive": "effects_a",
    "self_debuff": "effects_b", "hot": "raid_frames", "dot": "dot_tracker",
    "debuff": "dot_tracker", "cooldown": "cooldowns", "tactical": "effects_a",
    "implant": "effects_a", "relic": "effects_a",
}
COLORS = {
    "assassin_shadow": [120, 60, 160, 255], "sorcerer_sage": [150, 90, 210, 255],
    "juggernaut_guardian": [200, 60, 50, 255], "marauder_sentinel": [230, 110, 40, 255],
    "mercenary_commando": [60, 140, 210, 255], "powertech_vanguard": [230, 180, 40, 255],
    "operative_scoundrel": [60, 170, 110, 255], "sniper_gunslinger": [110, 150, 80, 255],
    "warrior_knight": [215, 85, 45, 255], "inquisitor_consular": [135, 75, 185, 255],
    "bounty_hunter_trooper": [145, 160, 125, 255], "agent_smuggler": [85, 160, 95, 255],
    "tactical": [205, 175, 95, 255], "implant": [215, 120, 195, 255], "relic": [90, 185, 200, 255],
}
DSL_DEFAULTS = {"display_text": "", "cooldown_ready_secs": 0.0, "track_outside_combat": True}
MECHANICS = (
    "is_aoe_refresh", "aoe_refresh_immediate", "is_refreshed_on_modify", "default_charges",
    "single_instance_per_target", "ignore_effect_removed", "ignore_refreshes", "refresh_scope",
)


def event(trigger):
    out = {"type": EVENTS[trigger["type"]]}
    for key in ("abilities", "effects"):
        if key in trigger:
            if ids := [v for v in trigger[key] if isinstance(v, int)]:
                out["ids"] = ids
            if names := [v for v in trigger[key] if isinstance(v, str)]:
                out["names"] = names
    for key in ("source", "target"):
        if key in trigger:
            out[key] = PARTICIPANTS[trigger[key]]
    for key in ("direction", "mitigation"):
        if key in trigger:
            out[key] = trigger[key]
    if set(trigger) - {"type", "abilities", "effects", "source", "target", "direction", "mitigation"}:
        raise ValueError(f"Unknown trigger fields: {trigger}")
    return out


def split_effect(entry):
    e = dict(entry)
    if e.pop("enabled", False):
        raise ValueError(f"Catalogue effects must be disabled: {e['id']}")
    facts = {key: e.pop(key) for key in ("id", "name", "disciplines", "duration_secs") if key in e}
    facts["trigger"] = event(e.pop("trigger"))
    if e.pop("is_affected_by_alacrity", False):
        facts["alacrity"] = True
    if "icon_ability_id" in e:
        facts["icon"] = e.pop("icon_ability_id")
    meta = e.pop("catalogue")
    facts.update(meta)
    mechanics = {key: e.pop(key) for key in MECHANICS if key in e}
    if "refresh_abilities" in e:
        mechanics["refreshed_by"] = e.pop("refresh_abilities")
    if "modifiers" in e:
        mechanics["duration_rules"] = [{**m, "trigger": event(m["trigger"])} for m in e.pop("modifiers")]
    if mechanics:
        facts["mechanics"] = mechanics
    category = meta["category"]
    text = facts["name"].removesuffix(" Cooldown") if (
        category == "cooldown" and facts["name"].endswith(" Cooldown")
    ) else ""
    defaults = {
        "color": COLORS.get(category, COLORS.get(facts["id"].partition(".")[0])),
        "display_targets": [TARGETS[category]],
        "display_text": text,
        "cooldown_ready_secs": 10.0 if category == "cooldown" else 0.0,
        "track_outside_combat": category not in ("dot", "debuff"),
        "track_uptime": False,
        "show_single_stack": False,
        "stack_priority": False,
    }
    if set(e) - set(defaults):
        raise ValueError(f"Unknown effect fields for {facts['id']}: {set(e) - set(defaults)}")
    # A key the entry leaves out means the DSL's own default, not the category's
    e = {**DSL_DEFAULTS, **e} if meta.get("source") == "curated" else {"display_text": "", **e}
    return facts, {key: v for key, v in e.items() if v != defaults[key]}

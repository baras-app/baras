# Changelog voice

Describe the current app in third person and present tense. Group changes by the area players use.
This makes a fix easy to find even if several commits or subsystems contributed to it.

| Change | Example wording |
| --- | --- |
| Feature | The encounter sidebar groups pulls by area. |
| Setting | Pull Start Times controls which time appears beside each pull. |
| Fix | Closing a menu or dialog no longer freezes the window. |

Use the app's actual labels, SWTOR terminology and sentence case. Explain any action the player
needs to take. Avoid commit-style openings such as “Added” or “Fixed an issue where”.
Keep Bugfixes last with an area prefix on each line, such as “Analysis: …”.

The release bot sends the Markdown to Discord. Keep each paragraph or bullet on one physical line
and use headings and bullets instead of tables in the published notes.
See the [checker](../../../../tools/changelog_check.py) for the enforced format.

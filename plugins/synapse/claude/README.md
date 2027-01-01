# Synapse for claude

Self-contained Agent Plugin for local stdio using an existing native Synapse binary on PATH. Install the platform-appropriate binary and configure its existing appdata before loading this plugin. No hooks, monitors, secrets or automatic setup are bundled in this pack. For a configured remote Synapse server, use the legacy remote plugin or configure the HTTP connector explicitly in the client. Do not replace a remote server connection with local stdio without choosing that change.

Generated from plugins/synapse/skills using scripts/generate-native-plugins.py.

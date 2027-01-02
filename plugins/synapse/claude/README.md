# Synapse for Claude Code

This plugin starts Synapse on your own computer and teaches your assistant to use it. It doesn't contain Synapse itself, so [install it](https://github.com/dinglebear-ai/synapse#install-it) first. Your terminal must know the command `synapse`.

It asks for no settings. Synapse finds your servers in `~/.ssh/config` and in [its own settings](https://github.com/dinglebear-ai/synapse/blob/main/docs/CONFIG.md). It can change things on them, and asks first where work can be lost.

To use a Synapse that runs on another computer, take the [plugin that connects to an address](https://github.com/dinglebear-ai/synapse/tree/main/plugins/synapse) instead.

This folder is made by `scripts/generate-native-plugins.py`. Don't change it by hand.

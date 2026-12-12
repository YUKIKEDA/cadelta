# SPDX-License-Identifier: Apache-2.0
"""Sphinx configuration for the Japanese user documentation of cadelta.

Build command:

    sphinx-build -W --keep-going -b html -c docs docs/ja out/docs/html/ja
    cargo doc --workspace --no-deps
"""

from __future__ import annotations

import re
from pathlib import Path

_DOCS = Path(__file__).resolve().parent
_ROOT = _DOCS.parent

_version = re.search(
    r'version\s*=\s*"(\d+\.\d+\.\d+)"',
    (_ROOT / "Cargo.toml").read_text("utf-8"),
)
project = "cadelta"
author = "cadelta contributors"
copyright = "cadelta contributors, Apache-2.0"  # noqa: A001
release = _version.group(1) if _version else "0.1.0"
version = release

language = "ja"

extensions = [
    "myst_parser",
    "sphinx_design",
    "sphinx_copybutton",
    "sphinxcontrib.mermaid",
]

source_suffix = {".md": "markdown"}
root_doc = "index"
exclude_patterns = ["_build", "**/.ipynb_checkpoints"]

# --- MyST ----------------------------------------------------------------------------------
myst_enable_extensions = [
    "amsmath",
    "colon_fence",
    "deflist",
    "dollarmath",
    "fieldlist",
    "tasklist",
    "attrs_inline",
]
myst_heading_anchors = 3
myst_fence_as_directive = ["mermaid"]
mermaid_version = "11.4.1"

highlight_language = "rust"
pygments_style = "friendly"
pygments_dark_style = "monokai"

# --- Theme ----------------------------------------------------------------------------------
html_theme = "furo"
html_title = f"cadelta {release}"
html_static_path = ["_static"]
html_css_files = ["custom.css"]
html_sidebars = {
    "**": [
        "sidebar/scroll-start.html",
        "sidebar/brand.html",
        "sidebar/search.html",
        "sidebar/navigation.html",
        "sidebar/scroll-end.html",
    ]
}
html_theme_options = {
    "source_repository": "https://github.com/YUKIKEDA/cadelta/",
    "source_branch": "main",
    "source_directory": "docs/ja/",
    "navigation_with_keys": True,
    "top_of_page_buttons": ["view", "edit"],
    "light_css_variables": {
        "color-brand-primary": "#2a5ada",
        "color-brand-content": "#2a5ada",
        "font-stack": "Inter, system-ui, -apple-system, 'Segoe UI', 'Hiragino Sans', 'Yu Gothic UI', sans-serif",
        "font-stack--monospace": "'JetBrains Mono', 'Cascadia Code', Consolas, monospace",
    },
    "dark_css_variables": {
        "color-brand-primary": "#8fb0ff",
        "color-brand-content": "#8fb0ff",
    },
}

copybutton_prompt_text = r"^\$ |^PS> "
copybutton_prompt_is_regexp = True

suppress_warnings = ["myst.header"]
nitpicky = False

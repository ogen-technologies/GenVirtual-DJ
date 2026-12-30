"""Desktop and diagnostic kits share the same guides and captures."""

ROOT_GUIDES = ("LICENSE", "README.md", "CONTRIBUTING.md", "SECURITY.md", "CHANGELOG.md")
INTEGRATION = "proofs/integration-rc5.json"
GUIDES = (
    "INSTALLATION.md", "UI.md", "ARCHITECTURE.md", "MIDI.md", "SCENE.md", "PITCH.md", "VALIDATION.md",
    "premier-mix.png", "preparation-rc5.png", "glissement.png", "depart-mesure.png",
    "scene-depart.png", "scene-casque-compact.png", "proofs/scene-mix.json.gz",
    "VALIDATION-1.0.0-rc.4.md", "proofs/integration-rc4.json",
    "console-rc4.png", "ecoute-compact.png", "sortie-muette.png", "bureau.png", "perte-casque.png",
    "VALIDATION-1.0.0-rc.2.md", "proofs/integration-rc2.json", "DECISIONS.md", "LICENCES.md",
    "console-identite.png", "identite.png",
    "console-rc2.png", "demarrage-rc2.png", "menu-rc2.png", "saisie-rc2.png",
    "preparation-rc.png", "diagnostic-rc.png", "ancres-rc.png", "suivi-compact.png",
    "platine-compact.png", "midi-compact.png", "ondes-shape.png",
    INTEGRATION, "proofs/cb-rc5.json.gz", "proofs/cb-rc4.json.gz", "proofs/feedback-rc4.json.gz", "proofs/windows-rc4.json.gz",
    "proofs/feedback-rc2.json.gz", "proofs/windows-rc2.json.gz",
    # Small reference reports for the previous candidate's timing comparisons.
    "VALIDATION-1.0.0-rc.1.md", "proofs/integration-rc.json", "proofs/cb-rc.json.gz",
    "proofs/feedback-rc.json.gz", "proofs/windows-rc.json.gz",
)
STAGE_TOOLS = ("stage.py", "check-stage.py", "test_stage.py")


def shared_files():
    """Files installed in the Debian docs and in the diagnostic ZIP."""
    yield from ROOT_GUIDES
    yield from ("resources/genvirtual-dj.svg", "resources/genvirtual-dj-light.svg")
    yield from ("docs/" + p for p in GUIDES)
    yield from ("tools/" + p for p in STAGE_TOOLS)

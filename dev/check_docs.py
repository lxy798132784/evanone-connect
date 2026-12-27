"""校验仓库 Markdown 文档中的本地链接、锚点与图片路径。"""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
DOCS = [
    ROOT / "README.md",
    ROOT / "README.en.md",
    ROOT / "CONTRIBUTING.md",
    ROOT / "SECURITY.md",
    ROOT / "CHANGELOG.md",
    *sorted((ROOT / "docs").glob("*.md")),
]


def github_slug(heading):
    s = heading.strip().lower()
    s = re.sub(r"[^\w\s-]", "", s)
    return s.replace(" ", "-")


def anchors_of(path):
    clean = re.sub(r"<!--.*?-->", "", path.read_text(encoding="utf-8"), flags=re.S)
    return {github_slug(h) for h in re.findall(r"^#{1,6}\s+(.+)$", clean, flags=re.M)}


def check(path, anchor_map):
    text = path.read_text(encoding="utf-8")
    clean = re.sub(r"<!--.*?-->", "", text, flags=re.S)
    issues = []

    for link in re.findall(r"\[[^\]]*\]\(([^)]+)\)", clean):
        if link.startswith(("http://", "https://", "mailto:")):
            continue
        target, _, frag = link.partition("#")
        target_path = (path.parent / target).resolve() if target else path.resolve()
        if target and not target_path.exists():
            issues.append(f"missing file: {link}")
        elif frag and target_path in anchor_map and frag not in anchor_map[target_path]:
            issues.append(f"missing anchor: {link}")

    for src in re.findall(r'<img[^>]+src="([^"]+)"', clean):
        if not src.startswith(("http://", "https://")) and not (path.parent / src).exists():
            issues.append(f"missing image: {src}")

    return issues


def main():
    anchor_map = {doc.resolve(): anchors_of(doc) for doc in DOCS}
    total = 0
    for doc in DOCS:
        issues = check(doc, anchor_map)
        total += len(issues)
        rel = doc.relative_to(ROOT)
        if issues:
            print(f"[FAIL] {rel}")
            for item in issues:
                print(f"  - {item}")
        else:
            print(f"[OK]   {rel}")
    return 1 if total else 0


if __name__ == "__main__":
    sys.exit(main())

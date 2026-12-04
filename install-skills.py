#!/usr/bin/env python3
"""Install bundled skills (merge-danger, watchdog-setup, watchdog-cleanup) for both harnesses.

Without options, links merge-danger into this checkout. --global links into
~/.claude/skills and ~/.agents/skills. Override the destinations for other
projects or isolated verification. Existing unrelated skills are preserved.
"""
import argparse
import os
from pathlib import Path

ROOT = Path(__file__).resolve().parent
BUNDLED = ('merge-danger', 'watchdog-setup', 'watchdog-cleanup')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--claude-skills-dir', type=Path)
    parser.add_argument('--codex-skills-dir', type=Path)
    parser.add_argument('--global', dest='account', action='store_true',
                        help='Install into ~/.claude/skills and ~/.agents/skills')
    parser.add_argument('--skill', action='append', choices=BUNDLED,
                        help='Skill to install (repeatable); default: merge-danger, or all with --global')
    args = parser.parse_args()
    base = Path.home() if args.account else ROOT
    claude = args.claude_skills_dir or base/'.claude/skills'
    codex = args.codex_skills_dir or base/'.agents/skills'
    skills = args.skill or (BUNDLED if args.account else ('merge-danger',))
    links = []
    for name in dict.fromkeys(skills):
        source = ROOT/'skills'/name
        for root in dict.fromkeys(r.expanduser().absolute() for r in (claude, codex)):
            links.append((source, root/name))
    for source, target in links:
        if target.exists() or target.is_symlink():
            if not target.is_symlink() or target.resolve() != source:
                parser.error('Refusing to overwrite another skill: ' + str(target))
    for source, target in links:
        target.parent.mkdir(parents=True, exist_ok=True)
        if not target.is_symlink():
            # Inside this checkout a relative link survives moves; elsewhere use the real path.
            inside = target.parent.is_relative_to(ROOT)
            target.symlink_to(os.path.relpath(source, target.parent) if inside else source,
                              target_is_directory=True)
        print('Installed ' + str(target))


if __name__ == '__main__':
    main()

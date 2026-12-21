#!/usr/bin/env python3
"""Point d’entrée historique du corpus synthétique d’échecs."""
from pathlib import Path
import runpy

if __name__ == '__main__':
    replay = Path(__file__).resolve().parents[2] / 'bench/public-checks/replay-failures.py'
    runpy.run_path(str(replay), run_name='__main__')

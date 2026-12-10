"""Command-line entry point for the dcleaner V17 CAD model."""
from argparse import ArgumentParser
from pathlib import Path

from dcleaner.assembly import build


def main():
    parser = ArgumentParser(description="Generate the dcleaner V17 STEP and STL files.")
    parser.add_argument("--output", type=Path, default=Path("exports"),
                        help="Output directory (default: exports).")
    args = parser.parse_args()
    build(args.output)


if __name__ == "__main__":
    main()

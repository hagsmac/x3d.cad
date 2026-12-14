# Everything here is a one-liner you will forget. So: a Makefile.
CARGO ?= cargo
EX    := $(CARGO) run --release --example

.PHONY: help build lab map fillet jitter chamfer render clean

help:
	@echo "make lab      - full instrumented bracket pipeline -> out/"
	@echo "make render   - out/bracket.obj -> out/bracket.html (interactive viewer)"
	@echo "make map      - two-axis boolean stability map (the important one)"
	@echo "make fillet   - where the rolling-ball fillet works and where it panics"
	@echo "make jitter   - how deterministic a boolean really is"
	@echo "make chamfer  - tool-solid chamfers, four placements"
	@echo "make build    - compile everything"

build:
	$(CARGO) build --release --examples

lab: build
	$(EX) bracket_lab | tee out/lab.log
	$(MAKE) render

render:
	python3 tools/render.py out/bracket.obj out/bracket.html

map: build
	$(EX) stability_map

fillet: build
	$(EX) fillet_probe

jitter: build
	$(EX) jitter_probe

chamfer: build
	$(EX) chamfer_probe

clean:
	$(CARGO) clean

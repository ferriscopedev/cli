.DEFAULT_GOAL := docs

NPM ?= npm
DOCS_DIR := docs
DOCS_STAMP := $(DOCS_DIR)/node_modules/.package-lock-installed

API_DIR ?= $(CURDIR)/../api

.PHONY: docs docs-dev docs-check docs-linkcheck docs-serve docs-clean test-installers test-e2e

test-e2e:
	FERRISCOPE_API_DIR=$(API_DIR) python3 -m unittest -v tests/test_e2e.py

test-installers:
	python3 -m unittest -v tests/test_installers.py

docs: $(DOCS_STAMP)
	cd $(DOCS_DIR) && $(NPM) run build

docs-dev: $(DOCS_STAMP)
	cd $(DOCS_DIR) && $(NPM) run dev

docs-check: docs
	cd $(DOCS_DIR) && $(NPM) run types:check

docs-linkcheck: docs

docs-serve: docs
	cd $(DOCS_DIR) && $(NPM) run start

$(DOCS_STAMP): $(DOCS_DIR)/package.json $(DOCS_DIR)/package-lock.json
	cd $(DOCS_DIR) && $(NPM) ci
	touch $(DOCS_STAMP)

docs-clean:
	rm -rf $(DOCS_DIR)/out $(DOCS_DIR)/.next $(DOCS_DIR)/.source $(DOCS_DIR)/tsconfig.tsbuildinfo

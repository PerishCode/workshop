#!/usr/bin/env node
import { fileURLToPath } from "node:url";
import { main } from "../dist/index.js";

const root = fileURLToPath(new URL("../../..", import.meta.url));
process.exitCode = await main(root, process.argv.slice(2));

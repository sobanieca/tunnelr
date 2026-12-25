# Architecture decisions

Each file is one accepted decision, named by a short slug: Context, Decision, Consequences. Presence
means accepted. There are no numbers and no status field. When a decision changes, rewrite its file.
When it is dropped, delete the file.

| Decision | Summary |
| --- | --- |
| [secret-path](secret-path.md) | `--secret-path`: the client lets in only HTTP requests with a secret in the path, or in the cookie a browser gets |

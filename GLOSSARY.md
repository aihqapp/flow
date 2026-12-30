# Flow Voice

Flow Voice brings Dictation, Ask and Computer Use into one app.

## Computer Use

**Task** is a goal the person submits for Computer Use in a chosen app or browser session.

**Plan** means the ordered actions and checks proposed for one **task**, including where they may run and what result to look for.

**Plan approval** is the [task-specific permission](docs/adr/0001-computer-use-plans.md) to carry out the routine actions in one reviewed **plan** once. The [plan build](docs/computer-use.md#internal-plan-build) defaults to plan approval. The standard build reviews each action.

**Sensitive action** means an action with consequences such as sending, paying, deleting or changing access. [ADR 0001](docs/adr/0001-computer-use-plans.md#proposed-decision) describes the internal build’s approval policy.

**Verified result** means an outcome Flow can confirm from the target itself. Sending input alone does not establish a **verified result**.

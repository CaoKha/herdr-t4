# With the sidebar hidden, the layout keeps working

A mod instance Herdr hides stays alive and its timers keep running; it just doesn't draw and doesn't receive `<mod>.<command>`. So every key command is handled by the always-shown `t3-tabs`, never by a sidebar list, and what the keys need from the lists goes through `shared`: `cmd-]` and `cmd-[` walk the order the Agents list last published.

## Consequences

Hiding the sidebar changes nothing a key does. While it's hidden the layout says nothing of how the agents are doing; Herdr's own notice still tells the person when one needs them.

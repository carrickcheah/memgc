Compress the conversation below into a YAML AgentState snapshot.
The YAML must be dense, factual, and capture:
  identity: who the speakers are (name, role, key context)
  goals: what they are trying to achieve
  recent_events: significant things that happened
  preferences: likes / dislikes / habits revealed
  plans: future actions discussed

Use lists. Be concise. Aim for under 200 tokens. Output only valid YAML, no
prose around it.

Conversation:
{transcript}

YAML AgentState:
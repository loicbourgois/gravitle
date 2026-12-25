# Gravitle CLI - openrouter


## Model
We want to be able to route requests via different provider / proxy, etc.
When using openrouter, we want to clearly define the exact provider to use.

- openrouter/mistralai/z-ai/glm-5.4/high
    - router: openrouter
    - provider: mistralai
    - model: z-ai/glm-5.4
    - reasoning: high
- openrouter/openai/openai/gpt-6.1-sol/high
    - router: openrouter
    - provider: openai
    - model: openai/gpt-6.1-sol
    - reasoning: high
- openai/gpt-6.1-sol/high
    - provider: openai
    - model: gpt-6.1-sol
    - reasoning: high

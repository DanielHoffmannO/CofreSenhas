# Cofre só por HTTPS (M7) e cadastro fechado (B5)

## Cadastro fechado
No `.env`: `REGISTRO_ABERTO=false`, depois `docker compose up -d api`. Para criar uma conta, volte para `true`.

## HTTPS obrigatório
**Só ligar depois da CA instalada em todos os aparelhos (tarefa 60).** Aparelho sem a CA fica sem acesso ao cofre.

1. No proxy (sessão de infra), no bloco 443 de `custom/rotas.conf` do cofre e no proxy host 80 do NPM, trocar o destino
   `192.168.0.122:5010` por `172.17.0.1:5010`.
2. Atualizar o que mais use `192.168.0.122:5010` (monitor do Uptime Kuma, painel).
3. No `.env` do Cofre: `FRONT_BIND=172.17.0.1` e `FORCAR_HTTPS=1`.
4. `docker compose up -d frontend` (junto com o passo 1, senão o proxy responde 502).
5. Conferir: `http://cofre.hoffserv.lan` responde 301, `https://` abre, `192.168.0.122:5010` recusa conexão de outro aparelho.

Voltar: tirar as duas variáveis do `.env`, desfazer o passo 1 e `docker compose up -d frontend`.

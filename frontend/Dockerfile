FROM node:20-alpine AS build
WORKDIR /app
COPY package.json ./
RUN npm install
COPY . .
RUN npm run build

FROM nginx:alpine
RUN rm /etc/nginx/conf.d/default.conf
# Template: o entrypoint do nginx só troca variáveis de ambiente definidas.
COPY nginx.conf /etc/nginx/templates/default.conf.template
ENV FORCAR_HTTPS=0
COPY --from=build /app/dist /usr/share/nginx/html
EXPOSE 80
CMD ["nginx", "-g", "daemon off;"]

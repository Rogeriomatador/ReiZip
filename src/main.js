import "./styles.css";

console.log("ReiZip carregou o main.js");

const app = document.querySelector("#app");

app.innerHTML = `
  <div class="teste">
    <h1>ReiZip abriu!</h1>
    <p>Se você está vendo isso, o JavaScript está funcionando.</p>
    <button id="btn">Testar botão</button>
    <p id="msg"></p>
  </div>
`;

document.querySelector("#btn").addEventListener("click", () => {
  document.querySelector("#msg").textContent = "Botão funcionando!";
});
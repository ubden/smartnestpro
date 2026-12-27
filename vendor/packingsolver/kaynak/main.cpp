// SmartNestPro giyotin çözücüsü.
//
// Standart girdiden tek satır JSON okur: {"instance": <PackingSolver örneği>, "seconds": 10, "mode": "anytime"}
// Her daha iyi çözümde standart çıktıya tek satır yazar: {"found": "<CSV sertifika>", "bins": [plaka türleri]}
// Sonunda {"done": true} veya {"error": "..."}. Girdi kapanırsa (uygulama kapandı) hemen çıkar.
#include "packingsolver/rectangleguillotine/instance_builder.hpp"
#include "packingsolver/rectangleguillotine/optimize.hpp"

#include <cstdlib>
#include <iostream>
#include <mutex>
#include <sstream>
#include <string>
#include <thread>

using namespace packingsolver;
using namespace packingsolver::rectangleguillotine;

namespace
{
std::mutex out;
std::string last;

void send(const nlohmann::json& message)
{
    std::cout << message.dump() << "\n" << std::flush;
}

void found(const packingsolver::Output<Instance, Solution>& output)
{
    const Solution& best = output.solution_pool.best();
    // Yarım çözüm (bütün parçalar yerleşmemiş) de yararlıdır; boş olan değildir.
    if (best.number_of_items() == 0)
        return;
    std::stringstream certificate;
    best.write(certificate);
    std::lock_guard<std::mutex> lock(out);
    if (certificate.str() == last)
        return;
    last = certificate.str();
    nlohmann::json bins = nlohmann::json::array();
    for (BinPos i = 0; i < best.number_of_different_bins(); ++i)
        bins.push_back(best.bin(i).bin_type_id);
    send({{"found", last}, {"bins", bins}});
}
}

int main()
{
    std::ios::sync_with_stdio(false);
    try {
        std::string line;
        std::getline(std::cin, line);
        nlohmann::json request = nlohmann::json::parse(line);
        std::thread([] {
            std::string rest;
            while (std::getline(std::cin, rest)) {
            }
            std::_Exit(0);
        }).detach();

        InstanceBuilder builder;
        std::istringstream stream(request["instance"].dump());
        builder.read(stream);
        const Instance instance = builder.build();

        OptimizeParameters parameters;
        parameters.verbosity_level = 0;
        parameters.linear_programming_solver_name = columngenerationsolver::SolverName::Highs;
        std::stringstream mode(request.value("mode", "anytime"));
        mode >> parameters.optimization_mode;
        parameters.timer.reset_time();
        parameters.timer.set_time_limit(request.value("seconds", 10.0));
        parameters.memory_limit_megabytes = request.value("memory", 1500);
        parameters.new_solution_callback = found;
        const auto output = optimize(instance, parameters);
        found(output);
        std::lock_guard<std::mutex> lock(out);
        send({{"done", true}});
    } catch (const std::exception& e) {
        std::lock_guard<std::mutex> lock(out);
        send({{"error", e.what()}});
    }
    std::cout << std::flush;
    // Kitaplığın bekleyen iş parçacıkları çıkışı geciktirmesin.
    std::_Exit(0);
}
